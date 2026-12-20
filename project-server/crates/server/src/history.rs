pub(super) use shrimply_project_protocol::history::*;

pub(super) async fn migrate(db: &mut turso::Connection) -> Result<(), Failure> {
    initialize(db, crate::store::decode_document).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_value::Value;
    use std::collections::BTreeMap;
    use turso::Connection;

    async fn object_bytes(db: &Connection) -> i64 {
        query_one(db, "SELECT sum(length(object)) FROM project_objects", ())
            .await
            .unwrap()
            .get(0)
            .unwrap()
    }

    #[tokio::test]
    async fn migration_keeps_the_real_revision_and_reuses_unchanged_content() {
        let database = turso::Builder::new_local(":memory:").build().await.unwrap();
        let mut db = database.connect().unwrap();
        db.pragma_update("foreign_keys", "ON").await.unwrap();
        db.execute(
            "CREATE TABLE projects (id TEXT PRIMARY KEY, revision INTEGER NOT NULL, document BLOB NOT NULL)",
            (),
        )
        .await
        .unwrap();
        let mut document = Document::from([
            (
                "visual_tracks".into(),
                Value::Seq(
                    (0..PAGE_ENTRIES * 2 + 1)
                        .map(|item| {
                            Value::Map(BTreeMap::from([
                                (Value::String("id".into()), Value::String(item.to_string())),
                                (
                                    Value::String("data".into()),
                                    Value::String(format!(
                                        "{item}{}",
                                        "clip data ".repeat(INLINE_BYTES)
                                    )),
                                ),
                            ]))
                        })
                        .collect(),
                ),
            ),
            ("source".into(), Value::String("wait(1s)".into())),
            ("zero".into(), Value::F64(0.0)),
        ]);
        db.execute(
            "INSERT INTO projects VALUES ('test', 19, ?1)",
            [shrimply_rpc::encode(&document).unwrap()],
        )
        .await
        .unwrap();
        migrate(&mut db).await.unwrap();
        migrate(&mut db).await.unwrap();
        assert_eq!(branches(&db, "test").await.unwrap().branches[0].head, 19);
        let (migrated, prior_root) = load(&db, "test", 19).await.unwrap();
        assert_eq!(migrated, document);
        let before = object_bytes(&db).await;
        document.insert("source".into(), Value::String("wait(2s)".into()));
        document.insert("zero".into(), Value::F64(-0.0));
        let previous = (
            Reader {
                db: &db,
                project: "test",
            },
            &migrated,
            prior_root,
        );
        let (root, next) = Objects::pack(&document, Some(previous)).await.unwrap();
        assert_eq!(Objects::pack(&document, None).await.unwrap().0, root);
        next.write(&db, "test").await.unwrap();
        record(
            &db,
            "test",
            "test",
            Record {
                revision: 20,
                parent: Some(19),
                depth: 2,
                root,
                label: "Edit source",
            },
        )
        .await
        .unwrap();
        assert_eq!(load(&db, "test", 19).await.unwrap().0, migrated);
        assert_eq!(load(&db, "test", 20).await.unwrap().0, document);
        let Value::F64(zero) = load(&db, "test", 20).await.unwrap().0["zero"] else {
            panic!("float value")
        };
        assert_eq!(zero.to_bits(), (-0.0_f64).to_bits());
        assert!(object_bytes(&db).await - before < before / 100);

        let prior = document.clone();
        let Some(Value::Seq(items)) = document.get_mut("visual_tracks") else {
            panic!("clip sequence")
        };
        items.rotate_left(1);
        let Value::Map(clip) = &mut items[0] else {
            panic!("clip fields")
        };
        clip.insert(
            Value::String("label".into()),
            Value::String("edited clip".into()),
        );
        let previous = (
            Reader {
                db: &db,
                project: "test",
            },
            &prior,
            root,
        );
        let (root, objects) = Objects::pack(&document, Some(previous)).await.unwrap();
        assert_eq!(Objects::pack(&document, None).await.unwrap().0, root);
        let before = object_bytes(&db).await;
        objects.write(&db, "test").await.unwrap();
        record(
            &db,
            "test",
            "test",
            Record {
                revision: 21,
                parent: Some(20),
                depth: 3,
                root,
                label: "Edit timeline",
            },
        )
        .await
        .unwrap();
        assert_eq!(load(&db, "test", 21).await.unwrap().0, document);
        assert!(object_bytes(&db).await - before < before / 10);
        db.execute("DELETE FROM projects WHERE id = 'test'", ())
            .await
            .unwrap();
        let count: i64 = query_one(&db, "SELECT count(*) FROM project_objects", ())
            .await
            .unwrap()
            .get(0)
            .unwrap();
        assert_eq!(count, 0);
    }
}
