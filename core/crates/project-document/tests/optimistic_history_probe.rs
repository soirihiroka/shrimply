use std::{
    fs,
    sync::mpsc,
    time::{Duration, Instant},
};

use shrimply_project_document::project::{
    Project, PublishError, activate_attached_project, adopt_attached_snapshot,
    attached_publication_conflict, commit_edit_checked, commit_optimistic_coalesced_edit,
    committed_project, flush_history, has_unpublished_edits, history_destination, shutdown_history,
};

#[test]
fn edits_paint_before_publish_and_conflicts_release_after_reconciliation() {
    let directory =
        std::env::temp_dir().join(format!("optimistic-history-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&directory).unwrap();
    let path = directory.join("Probe.shrimp");
    let timeout = Duration::from_secs(8);
    let mut project = Project {
        name: "Initial".into(),
        ..Default::default()
    };
    let (started, publication) = mpsc::channel();
    let (unblock, server) = mpsc::channel();
    let mut refused_once = false;
    activate_attached_project(&project, &path, true, move |before, after, retry| {
        started
            .send((before.name.clone(), after.name.clone(), retry))
            .unwrap();
        match after.name.as_str() {
            "First" => {
                server
                    .recv_timeout(timeout)
                    .map_err(|error| PublishError::Retry(error.to_string()))?;
                Ok(())
            }
            "Conflict" => Err(PublishError::Conflict(
                "A peer edited the same field".into(),
            )),
            "Retry" if !refused_once => {
                refused_once = true;
                Err(PublishError::Retry(
                    "The publisher was temporarily unavailable".into(),
                ))
            }
            _ => Ok(()),
        }
    });

    project.name = "First".into();
    commit_optimistic_coalesced_edit(&project, "typing").unwrap();
    assert_eq!(
        publication.recv_timeout(timeout).unwrap(),
        ("Initial".into(), "First".into(), true)
    );
    project.name = "Final".into();
    commit_optimistic_coalesced_edit(&project, "typing").unwrap();
    assert_eq!(committed_project().unwrap().name, "Final");
    assert_eq!(history_destination(false).unwrap().name, "Initial");
    assert!(has_unpublished_edits());
    assert!(publication.try_recv().is_err());

    unblock.send(()).unwrap();
    flush_history().unwrap();
    assert_eq!(
        publication.recv_timeout(timeout).unwrap(),
        ("First".into(), "Final".into(), true)
    );
    assert!(!has_unpublished_edits());

    project.name = "Conflict".into();
    commit_optimistic_coalesced_edit(&project, "typing").unwrap();
    flush_history().unwrap();
    assert_eq!(
        publication.recv_timeout(timeout).unwrap(),
        ("Final".into(), "Conflict".into(), true)
    );
    let error = attached_publication_conflict().unwrap();
    let recovery_path = error.split("preserved in ").last().unwrap();
    assert!(fs::metadata(recovery_path).unwrap().len() > 0);
    project.name = "Resolve".into();
    assert!(commit_edit_checked(&project, "save").is_err());

    project.name = "Conflict".into();
    adopt_attached_snapshot(&project, Instant::now()).unwrap();
    assert!(attached_publication_conflict().is_none());
    project.name = "Resolve".into();
    commit_edit_checked(&project, "save").unwrap();
    assert_eq!(
        publication.recv_timeout(timeout).unwrap(),
        ("Conflict".into(), "Resolve".into(), false)
    );

    project.name = "Retry".into();
    commit_optimistic_coalesced_edit(&project, "typing").unwrap();
    let expected = ("Resolve".into(), "Retry".into(), true);
    assert_eq!(publication.recv_timeout(timeout).unwrap(), expected);
    flush_history().unwrap();
    assert_eq!(publication.recv_timeout(timeout).unwrap(), expected);
    assert_eq!(committed_project().unwrap().name, "Retry");
    assert!(!has_unpublished_edits());

    shutdown_history().unwrap();
    fs::remove_file(recovery_path).unwrap();
    fs::remove_dir_all(directory).unwrap();
}
