use chrono::NaiveDate;
use ngebackup_core::backup::{
    delete_verified_sources, precheck_existing_backups, run_backup, BackupJob, BackupReport,
    BackupTarget, DuplicatePolicy, FileOutcome, FileReport, ProgressPhase,
};
use ngebackup_core::card::{detect_camera_card, inspect_card_fast, CardKind};
use ngebackup_core::classify::{scan_and_classify, MediaKind};
use ngebackup_core::index::{BackupHistoryRow, IndexDb};
use ngebackup_core::mounts::{
    gvfs_camera_label, parse_mountinfo, scan_gvfs_camera_mounts, unescape_mount_field,
    DriveWatcher, MountEvent, MountWatcher,
};
use ngebackup_core::naming::{parse_project_folder, project_folder_name, unique_dest_name};
use ngebackup_core::projects::list_projects;
use ngebackup_core::thumbs::Thumbnailer;
use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tempfile::tempdir;
use uuid::Uuid;
use walkdir::WalkDir;

fn write_bytes(path: &Path, data: &[u8]) {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).unwrap();
    }
    fs::write(path, data).unwrap();
}

#[test]
fn test_card_detection_markers() {
    let dir = tempdir().unwrap();
    assert_eq!(detect_camera_card(dir.path()), None);

    // Non-camera folder
    fs::create_dir_all(dir.path().join("Documents")).unwrap();
    assert_eq!(detect_camera_card(dir.path()), None);

    // DCIM (lowercase)
    let dcim_card = tempdir().unwrap();
    fs::create_dir_all(dcim_card.path().join("dcim/100MSDCF")).unwrap();
    assert_eq!(detect_camera_card(dcim_card.path()), Some(CardKind::Dcim));

    // Sony PRIVATE/M4ROOT
    let sony_card = tempdir().unwrap();
    fs::create_dir_all(sony_card.path().join("PRIVATE/M4ROOT/CLIP")).unwrap();
    assert_eq!(
        detect_camera_card(sony_card.path()),
        Some(CardKind::SonyM4Root)
    );

    // AVCHD
    let avchd_card = tempdir().unwrap();
    fs::create_dir_all(avchd_card.path().join("AVCHD")).unwrap();
    assert_eq!(
        detect_camera_card(avchd_card.path()),
        Some(CardKind::Avchd)
    );

    // Canon XF CONTENTS/CLIPS001
    let xf_card = tempdir().unwrap();
    fs::create_dir_all(xf_card.path().join("CONTENTS/CLIPS001")).unwrap();
    assert_eq!(
        detect_camera_card(xf_card.path()),
        Some(CardKind::CanonXf)
    );
}

#[test]
fn test_classification_and_sony_sidecar_association() {
    let card = tempdir().unwrap();
    // Photo + sidecar
    write_bytes(&card.path().join("DCIM/100MSDCF/DSC00001.ARW"), b"rawdata");
    write_bytes(&card.path().join("DCIM/100MSDCF/DSC00001.xmp"), b"<xmp/>");
    write_bytes(&card.path().join("DCIM/100MSDCF/._DSC00001.ARW"), b"junk");

    // Sony video + M01 XML sidecar + skipped THM + MEDIAPRO.XML
    write_bytes(
        &card.path().join("PRIVATE/M4ROOT/CLIP/C0001.MP4"),
        b"videodata",
    );
    write_bytes(
        &card.path().join("PRIVATE/M4ROOT/CLIP/C0001M01.XML"),
        b"<xml/>",
    );
    write_bytes(&card.path().join("PRIVATE/M4ROOT/CLIP/C0001.THM"), b"thm");
    write_bytes(
        &card.path().join("PRIVATE/M4ROOT/MEDIAPRO.XML"),
        b"<mediapro/>",
    );
    write_bytes(
        &card.path().join("PRIVATE/M4ROOT/CLIP/ORPHAN.XML"),
        b"<orphan/>",
    );

    let planned = scan_and_classify(card.path()).unwrap();
    assert_eq!(planned.len(), 4);

    let names: Vec<String> = planned
        .iter()
        .map(|p| p.src.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert!(names.contains(&"DSC00001.ARW".to_string()));
    assert!(names.contains(&"DSC00001.xmp".to_string()));
    assert!(names.contains(&"C0001.MP4".to_string()));
    assert!(names.contains(&"C0001M01.XML".to_string()));

    let sony_xml = planned
        .iter()
        .find(|p| p.src.file_name().unwrap() == "C0001M01.XML")
        .unwrap();
    assert_eq!(sony_xml.kind, MediaKind::Video);
    assert!(sony_xml.sidecar_of.is_some());

    let xmp = planned
        .iter()
        .find(|p| p.src.file_name().unwrap() == "DSC00001.xmp")
        .unwrap();
    assert_eq!(xmp.kind, MediaKind::Photo);
    assert!(xmp.sidecar_of.is_some());
}

#[test]
fn test_naming_sanitize_parse_and_list_projects() {
    let date = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
    let folder = project_folder_name(date, "  Wedding: Bali/Day 1*  ").unwrap();
    assert_eq!(folder, "2026-12-13_Wedding- Bali-Day 1-");

    assert!(project_folder_name(date, "   ").is_err());

    let parsed = parse_project_folder(&folder).unwrap();
    assert_eq!(parsed.0, date);
    assert_eq!(parsed.1, "Wedding- Bali-Day 1-");
    assert_eq!(parse_project_folder("not_a_project"), None);

    let dest = tempdir().unwrap();
    fs::create_dir_all(dest.path().join("2026-12-10_Old")).unwrap();
    fs::create_dir_all(dest.path().join("2026-12-13_New")).unwrap();
    fs::create_dir_all(dest.path().join("RandomFolder")).unwrap();

    let projects = list_projects(dest.path()).unwrap();
    assert_eq!(projects.len(), 2);
    assert_eq!(projects[0].folder_name, "2026-12-13_New");
    assert_eq!(projects[1].folder_name, "2026-12-10_Old");
}

#[test]
fn test_unique_dest_name() {
    let dir = tempdir().unwrap();
    let p0 = unique_dest_name(dir.path(), "DSC00001.ARW");
    assert_eq!(p0.file_name().unwrap(), "DSC00001.ARW");

    fs::write(&p0, b"a").unwrap();
    let p1 = unique_dest_name(dir.path(), "DSC00001.ARW");
    assert_eq!(p1.file_name().unwrap(), "DSC00001_1.ARW");

    fs::write(&p1, b"b").unwrap();
    let p2 = unique_dest_name(dir.path(), "DSC00001.ARW");
    assert_eq!(p2.file_name().unwrap(), "DSC00001_2.ARW");
}

#[test]
fn test_mountinfo_parsing_and_unescape() {
    assert_eq!(unescape_mount_field("/media/user/SONY\\040FX6"), "/media/user/SONY FX6");

    let sample = "\
35 28 0:30 / / rw,relatime shared:1 - ext4 /dev/nvme0n1p2 rw
912 35 8:17 / /media/putu/SONY\\040CAM rw,nosuid,nodev,relatime - exfat /dev/sdb1 rw,fmask=0022
913 35 8:33 / /run/media/putu/CARD_01 rw,nosuid - vfat /dev/sdc1 rw
";
    let mounts = parse_mountinfo(sample);
    assert_eq!(mounts.len(), 3);
    assert_eq!(
        mounts[1].mount_point.to_string_lossy(),
        "/media/putu/SONY CAM"
    );
    assert_eq!(mounts[1].device, "/dev/sdb1");
    assert_eq!(mounts[1].fstype, "exfat");
    assert_eq!(
        mounts[2].mount_point.to_string_lossy(),
        "/run/media/putu/CARD_01"
    );
}

#[test]
fn test_full_backup_dedup_rename_and_stale_index() {
    let root = tempdir().unwrap();
    let card = root.path().join("card");
    let dest = root.path().join("dest");
    let db_path = root.path().join("index.db");
    fs::create_dir_all(&dest).unwrap();

    write_bytes(&card.join("DCIM/100MSDCF/IMG_001.JPG"), b"photo-one");
    write_bytes(&card.join("PRIVATE/M4ROOT/CLIP/C0001.MP4"), b"video-one");
    write_bytes(&card.join("PRIVATE/M4ROOT/CLIP/C0001M01.XML"), b"sidecar-one");

    let index = Arc::new(IndexDb::open(&db_path).unwrap());
    let date = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();

    // Run 1: copy to ProjectA
    let job1 = BackupJob {
        id: Uuid::new_v4(),
        card_id: Uuid::new_v4(),
        card_label: "CARD_A".into(),
        card_uuid: Some("UUID-1".into()),
        card_mount: card.clone(),
        destination_name: "SSD".into(),
        destination_root: dest.clone(),
        target: BackupTarget::New {
            date,
            name: "ProjectA".into(),
        },
        eject_after: false,
        duplicate_policy: DuplicatePolicy::Skip,
    };

    let rep1 = run_backup(&job1, &index, |_| {}, Arc::new(AtomicBool::new(false))).unwrap();
    assert!(rep1.all_verified);
    assert_eq!(rep1.copied, 3);
    assert_eq!(rep1.skipped, 0);
    assert_eq!(rep1.renamed, 0);
    assert_eq!(rep1.failed, 0);

    let proj_a = dest.join("2026-12-13_ProjectA");
    assert!(proj_a.join("Photo/IMG_001.JPG").exists());
    assert!(proj_a.join("Video/C0001.MP4").exists());
    assert!(proj_a.join("Video/C0001M01.XML").exists());

    // Run 2: same card to ProjectB -> all skipped as global duplicates!
    let job2 = BackupJob {
        id: Uuid::new_v4(),
        card_id: job1.card_id,
        card_label: "CARD_A".into(),
        card_uuid: Some("UUID-1".into()),
        card_mount: card.clone(),
        destination_name: "SSD".into(),
        destination_root: dest.clone(),
        target: BackupTarget::New {
            date,
            name: "ProjectB".into(),
        },
        eject_after: false,
        duplicate_policy: DuplicatePolicy::Skip,
    };
    let rep2 = run_backup(&job2, &index, |_| {}, Arc::new(AtomicBool::new(false))).unwrap();
    assert!(rep2.all_verified);
    assert_eq!(rep2.copied, 0);
    assert_eq!(rep2.skipped, 3);

    // Run 3: make index entry for IMG_001.JPG stale by deleting ProjectA/Photo/IMG_001.JPG,
    // and pre-populate ProjectC/Photo/IMG_001.JPG with different content -> rename to IMG_001_1.JPG!
    fs::remove_file(proj_a.join("Photo/IMG_001.JPG")).unwrap();
    let proj_c = dest.join("2026-12-13_ProjectC");
    write_bytes(&proj_c.join("Photo/IMG_001.JPG"), b"different-content");

    let job3 = BackupJob {
        id: Uuid::new_v4(),
        card_id: job1.card_id,
        card_label: "CARD_A".into(),
        card_uuid: Some("UUID-1".into()),
        card_mount: card.clone(),
        destination_name: "SSD".into(),
        destination_root: dest.clone(),
        target: BackupTarget::Existing(proj_c.clone()),
        eject_after: false,
        duplicate_policy: DuplicatePolicy::Skip,
    };
    let rep3 = run_backup(&job3, &index, |_| {}, Arc::new(AtomicBool::new(false))).unwrap();
    assert!(rep3.all_verified);
    assert_eq!(rep3.renamed, 1);
    assert_eq!(rep3.skipped, 2); // video + sidecar still exist in ProjectA
    assert!(proj_c.join("Photo/IMG_001_1.JPG").exists());
}

#[test]
fn test_delete_verified_sources_safety() {
    let root = tempdir().unwrap();
    let f1 = root.path().join("a.jpg");
    let f2 = root.path().join("b.jpg");
    fs::write(&f1, b"1").unwrap();
    fs::write(&f2, b"2").unwrap();

    // Report with failure -> must refuse
    let bad_report = BackupReport {
        job_id: Uuid::new_v4(),
        card_id: Uuid::new_v4(),
        project_path: root.path().to_path_buf(),
        started_at: "".into(),
        finished_at: "".into(),
        copied: 1,
        skipped: 0,
        renamed: 0,
        moved: 0,
        failed: 1,
        bytes_copied: 1,
        cancelled: false,
        all_verified: false,
        eject_after: false,
        files: vec![
            FileReport {
                src: f1.clone(),
                dest: None,
                hash: None,
                size: 1,
                outcome: FileOutcome::Copied,
            },
            FileReport {
                src: f2.clone(),
                dest: None,
                hash: None,
                size: 1,
                outcome: FileOutcome::Failed("VerifyMismatch".into()),
            },
        ],
    };
    assert!(delete_verified_sources(&bad_report).is_err());
    assert!(f1.exists());
    assert!(f2.exists());

    // Fully verified report -> deletes verified sources
    let ok_report = BackupReport {
        job_id: Uuid::new_v4(),
        card_id: Uuid::new_v4(),
        project_path: root.path().to_path_buf(),
        started_at: "".into(),
        finished_at: "".into(),
        copied: 1,
        skipped: 1,
        renamed: 0,
        moved: 0,
        failed: 0,
        bytes_copied: 1,
        cancelled: false,
        all_verified: true,
        eject_after: false,
        files: vec![
            FileReport {
                src: f1.clone(),
                dest: None,
                hash: None,
                size: 1,
                outcome: FileOutcome::Copied,
            },
            FileReport {
                src: f2.clone(),
                dest: None,
                hash: None,
                size: 1,
                outcome: FileOutcome::SkippedDuplicate,
            },
        ],
    };
    let deleted = delete_verified_sources(&ok_report).unwrap();
    assert_eq!(deleted, 2);
    assert!(!f1.exists());
    assert!(!f2.exists());
}

#[test]
fn test_cancel_leaves_no_part_files() {
    let root = tempdir().unwrap();
    let card = root.path().join("card");
    let dest = root.path().join("dest");
    let db_path = root.path().join("index.db");
    fs::create_dir_all(&dest).unwrap();

    // Create an 8 MiB file (2 chunks of 4 MiB) and trigger cancel mid-copy after chunk 1
    let big_data = vec![0xABu8; 8 * 1024 * 1024];
    write_bytes(&card.join("DCIM/100CANON/IMG_BIG.CR3"), &big_data);

    let index = IndexDb::open(&db_path).unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_cb = Arc::clone(&cancel);

    let job = BackupJob {
        id: Uuid::new_v4(),
        card_id: Uuid::new_v4(),
        card_label: "CARD_C".into(),
        card_uuid: None,
        card_mount: card,
        destination_name: "SSD".into(),
        destination_root: dest.clone(),
        target: BackupTarget::New {
            date: NaiveDate::from_ymd_opt(2026, 12, 13).unwrap(),
            name: "CancelTest".into(),
        },
        eject_after: false,
        duplicate_policy: DuplicatePolicy::Skip,
    };

    let rep = run_backup(
        &job,
        &index,
        move |p| {
            if p.phase == ProgressPhase::Scanning
                || (p.phase == ProgressPhase::Copying && p.bytes_done == 0)
            {
                std::thread::sleep(std::time::Duration::from_millis(120));
            } else if p.phase == ProgressPhase::Copying && p.bytes_done > 0 {
                cancel_cb.store(true, Ordering::Relaxed);
            }
        },
        cancel,
    )
    .unwrap();

    assert!(rep.cancelled);
    assert!(!rep.all_verified);

    // Ensure no .ngebackup-part files remain anywhere in dest
    for entry in WalkDir::new(&dest).into_iter().flatten() {
        let name = entry.file_name().to_string_lossy();
        assert!(
            !name.ends_with(".ngebackup-part"),
            "Found leftover part file: {}",
            entry.path().display()
        );
    }
}

#[test]
fn test_gvfs_camera_detection_labels_and_watcher() {
    assert_eq!(
        gvfs_camera_label("gphoto2:host=NIKON_NIKON_DSC_Z_30_0000007004613", None),
        "NIKON DSC Z 30"
    );
    assert_eq!(
        gvfs_camera_label("mtp:host=SONY_ILCE-7M4_00112233", Some("SD Card")),
        "SONY ILCE-7M4 (SD Card)"
    );

    let root = tempdir().unwrap();
    let gvfs_dir = root.path().join("gvfs");
    let mountinfo = root.path().join("mountinfo");
    fs::create_dir_all(&gvfs_dir).unwrap();
    fs::write(&mountinfo, "").unwrap();

    // Non-camera GVFS share must be ignored
    fs::create_dir_all(gvfs_dir.join("smb-share:server=nas,share=docs/Photos")).unwrap();

    // MTP camera with storage subdir
    let mtp_storage = gvfs_dir
        .join("mtp:host=SONY_ILCE-7M4_00112233")
        .join("SD Card");
    fs::create_dir_all(mtp_storage.join("DCIM/100MSDCF")).unwrap();

    // Nikon gphoto2 camera with direct DCIM
    let nikon_root = gvfs_dir.join("gphoto2:host=NIKON_NIKON_DSC_Z_30_0000007004613");
    fs::create_dir_all(nikon_root.join("DCIM/102NZ_30")).unwrap();

    let found = scan_gvfs_camera_mounts(&gvfs_dir);
    assert_eq!(found.len(), 2);

    let nikon_mount = found.iter().find(|m| m.mount_point == nikon_root).unwrap();
    assert_eq!(nikon_mount.fstype, "gvfs-gphoto2");
    let fast_card = inspect_card_fast(
        nikon_mount.device.clone(),
        nikon_mount.mount_point.clone(),
        None,
    )
    .unwrap();
    assert!(fast_card.scanning);
    assert_eq!(fast_card.label, "NIKON DSC Z 30");

    // MountWatcher emits Added then Removed as GVFS dir appears/disappears
    let watcher_gvfs = root.path().join("gvfs_watch");
    fs::create_dir_all(&watcher_gvfs).unwrap();
    let mut watcher = MountWatcher::with_paths(mountinfo, Some(watcher_gvfs.clone()));
    assert!(watcher.poll_changes().is_empty());

    let cam_dir = watcher_gvfs.join("gphoto2:host=NIKON_NIKON_DSC_Z_30_0000007004613");
    fs::create_dir_all(cam_dir.join("DCIM/102NZ_30")).unwrap();
    let added = watcher.poll_changes();
    assert_eq!(added.len(), 1);
    assert!(matches!(&added[0], MountEvent::Added(m) if m.mount_point == cam_dir));

    fs::remove_dir_all(&cam_dir).unwrap();
    let removed = watcher.poll_changes();
    assert_eq!(removed.len(), 1);
    assert!(matches!(&removed[0], MountEvent::Removed(m) if m.mount_point == cam_dir));
}

#[test]
fn test_exif_embedded_thumbnail_extraction() {
    let root = tempdir().unwrap();
    let cache_dir = root.path().join("cache");
    let jpg_path = root.path().join("DSC_0001.JPG");

    // Encode a valid 160x120 JPEG thumbnail to embed inside APP1
    let thumb_img = image::DynamicImage::new_rgb8(160, 120);
    let mut thumb_bytes = Vec::new();
    thumb_img
        .write_to(&mut Cursor::new(&mut thumb_bytes), image::ImageFormat::Jpeg)
        .unwrap();
    assert!(thumb_bytes.len() >= 1024);

    // Construct a synthetic JPEG file whose APP1 contains the 160x120 thumbnail,
    // followed by unreadable/dummy primary payload to prove fast EXIF extraction succeeds.
    let mut file_bytes = Vec::new();
    file_bytes.extend_from_slice(&[0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x10]);
    file_bytes.extend_from_slice(b"Exif\0\0");
    file_bytes.extend_from_slice(&thumb_bytes);
    file_bytes.extend(std::iter::repeat_n(0x00u8, 256 * 1024));
    fs::write(&jpg_path, &file_bytes).unwrap();

    let thumbnailer = Thumbnailer::new(&cache_dir);
    let out = thumbnailer.get_thumbnail(&jpg_path).unwrap();
    assert!(out.exists());

    let loaded = image::open(&out).unwrap();
    assert_eq!(loaded.width(), 160);
    assert_eq!(loaded.height(), 120);
}

#[test]
fn test_duplicate_policy_copy_again() {
    let root = tempdir().unwrap();
    let card = root.path().join("card");
    let dest1 = root.path().join("dest1");
    let dest2 = root.path().join("dest2");
    let db_path = root.path().join("index.db");
    fs::create_dir_all(&dest1).unwrap();
    fs::create_dir_all(&dest2).unwrap();

    write_bytes(&card.join("DCIM/100NIKON/DSC_0001.JPG"), b"nikon-photo-1");
    write_bytes(&card.join("DCIM/100NIKON/DSC_0002.JPG"), b"nikon-photo-2");

    let index = Arc::new(IndexDb::open(&db_path).unwrap());
    let date = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();

    // Backup 1 to dest1/ProjectAlpha
    let job1 = BackupJob {
        id: Uuid::new_v4(),
        card_id: Uuid::new_v4(),
        card_label: "NIKON Z30".into(),
        card_uuid: None,
        card_mount: card.clone(),
        destination_name: "SSD1".into(),
        destination_root: dest1.clone(),
        target: BackupTarget::New {
            date,
            name: "ProjectAlpha".into(),
        },
        eject_after: false,
        duplicate_policy: DuplicatePolicy::CopyAgain,
    };
    let rep1 = run_backup(&job1, &index, |_| {}, Arc::new(AtomicBool::new(false))).unwrap();
    assert!(rep1.all_verified);
    assert_eq!(rep1.copied, 2);
    assert_eq!(rep1.skipped, 0);

    // Backup 2 to dest2/ProjectBeta with CopyAgain -> copies all files to second project
    let job2 = BackupJob {
        id: Uuid::new_v4(),
        card_id: job1.card_id,
        card_label: "NIKON Z30".into(),
        card_uuid: None,
        card_mount: card.clone(),
        destination_name: "BaliLens".into(),
        destination_root: dest2.clone(),
        target: BackupTarget::New {
            date,
            name: "ProjectBeta".into(),
        },
        eject_after: false,
        duplicate_policy: DuplicatePolicy::CopyAgain,
    };
    let rep2 = run_backup(&job2, &index, |_| {}, Arc::new(AtomicBool::new(false))).unwrap();
    assert!(rep2.all_verified);
    assert_eq!(rep2.copied, 2);
    assert_eq!(rep2.skipped, 0);
    assert!(dest1.join("2026-12-14_ProjectAlpha/Photo/DSC_0001.JPG").exists());
    assert!(dest2.join("2026-12-14_ProjectBeta/Photo/DSC_0001.JPG").exists());
    assert!(dest2.join("2026-12-14_ProjectBeta/Photo/DSC_0002.JPG").exists());

    // Backup 3 into the exact same dest2/ProjectBeta with CopyAgain -> skips duplicates inside same project
    let job3 = BackupJob {
        id: Uuid::new_v4(),
        card_id: job1.card_id,
        card_label: "NIKON Z30".into(),
        card_uuid: None,
        card_mount: card,
        destination_name: "BaliLens".into(),
        destination_root: dest2.clone(),
        target: BackupTarget::Existing(dest2.join("2026-12-14_ProjectBeta")),
        eject_after: false,
        duplicate_policy: DuplicatePolicy::CopyAgain,
    };
    let rep3 = run_backup(&job3, &index, |_| {}, Arc::new(AtomicBool::new(false))).unwrap();
    assert!(rep3.all_verified);
    assert_eq!(rep3.copied, 0);
    assert_eq!(rep3.skipped, 2);
}

#[test]
fn test_duplicate_policy_move_existing_and_precheck() {
    let root = tempdir().unwrap();
    let card = root.path().join("card");
    let dest_old = root.path().join("old_dest");
    let dest_new = root.path().join("balilens");
    let db_path = root.path().join("index.db");
    fs::create_dir_all(&dest_old).unwrap();
    fs::create_dir_all(&dest_new).unwrap();

    write_bytes(&card.join("DCIM/100NIKON/DSC_0001.JPG"), b"photo-one");
    write_bytes(&card.join("DCIM/100NIKON/DSC_0002.JPG"), b"photo-two");

    let index = Arc::new(IndexDb::open(&db_path).unwrap());
    let old_date = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
    let new_date = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();

    let job1 = BackupJob {
        id: Uuid::new_v4(),
        card_id: Uuid::new_v4(),
        card_label: "NIKON DSC Z 30".into(),
        card_uuid: None,
        card_mount: card.clone(),
        destination_name: "Backup Project".into(),
        destination_root: dest_old.clone(),
        target: BackupTarget::New {
            date: old_date,
            name: "Test Backup".into(),
        },
        eject_after: false,
        duplicate_policy: DuplicatePolicy::Skip,
    };
    let rep1 = run_backup(&job1, &index, |_| {}, Arc::new(AtomicBool::new(false))).unwrap();
    assert_eq!(rep1.copied, 2);

    // Add 1 brand-new photo on the card before second backup
    write_bytes(&card.join("DCIM/100NIKON/DSC_0003.JPG"), b"photo-three-new");

    let new_target = BackupTarget::New {
        date: new_date,
        name: "Kak Arik".into(),
    };
    let precheck = precheck_existing_backups(&card, &dest_new, &new_target, &index).unwrap();
    assert_eq!(precheck.duplicate_count, 2);
    assert_eq!(precheck.total_files, 3);
    assert_eq!(precheck.existing_projects, vec!["Test Backup".to_string()]);

    let job2 = BackupJob {
        id: Uuid::new_v4(),
        card_id: job1.card_id,
        card_label: "NIKON DSC Z 30".into(),
        card_uuid: None,
        card_mount: card,
        destination_name: "Balilens Projects".into(),
        destination_root: dest_new.clone(),
        target: new_target,
        eject_after: false,
        duplicate_policy: DuplicatePolicy::MoveExisting,
    };
    let rep2 = run_backup(&job2, &index, |_| {}, Arc::new(AtomicBool::new(false))).unwrap();
    assert!(rep2.all_verified);
    assert_eq!(rep2.moved, 2);
    assert_eq!(rep2.copied, 1);
    assert_eq!(rep2.skipped, 0);

    let new_proj = dest_new.join("2026-12-14_Kak Arik");
    assert!(new_proj.join("Photo/DSC_0001.JPG").exists());
    assert!(new_proj.join("Photo/DSC_0002.JPG").exists());
    assert!(new_proj.join("Photo/DSC_0003.JPG").exists());

    // Emptied old folder should be cleaned up automatically
    assert!(!dest_old.join("2026-12-13_Test Backup").exists());
}

#[test]
fn test_delete_and_clear_history() {
    let root = tempdir().unwrap();
    let db_path = root.path().join("index.db");
    let dest_file = root.path().join("Photo/DSC_0001.JPG");
    write_bytes(&dest_file, b"photo-one");

    let index = IndexDb::open(&db_path).unwrap();
    index
        .insert_file(
            "abc123",
            9,
            "DSC_0001.JPG",
            &dest_file,
            "CARD_1",
            "2026-12-14T10:00:00Z",
        )
        .unwrap();

    for (id, name, started) in [
        ("h1", "ProjOne", "2026-12-14T10:00:00Z"),
        ("h2", "ProjTwo", "2026-12-14T11:00:00Z"),
    ] {
        index
            .record_backup(&BackupHistoryRow {
                id: id.into(),
                card_label: "CARD_1".into(),
                card_uuid: None,
                project_path: root.path().join(name).to_string_lossy().into_owned(),
                destination_name: "SSD".into(),
                started_at: started.into(),
                finished_at: started.into(),
                status: "done".into(),
                copied: 1,
                skipped: 0,
                renamed: 0,
                failed: 0,
                bytes: 9,
            })
            .unwrap();
    }

    assert_eq!(index.history(10).unwrap().len(), 2);
    assert!(index.delete_backup("h1").unwrap());
    assert!(!index.delete_backup("h1").unwrap());

    let remaining = index.history(10).unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].id, "h2");

    // Deleting history must NOT affect the indexed files table or disk files
    assert!(dest_file.exists());
    assert_eq!(
        index.find_duplicate("abc123", 9).unwrap(),
        Some(dest_file.clone())
    );

    let cleared = index.clear_backups().unwrap();
    assert_eq!(cleared, 1);
    assert!(index.history(10).unwrap().is_empty());
    assert_eq!(index.find_duplicate("abc123", 9).unwrap(), Some(dest_file));
}
