use super::*;

#[test]
fn merges_identical_and_new_items_without_duplicating_or_activating() -> Result<()> {
    let first = Fixture::new()?;
    let second = Fixture::new()?;
    let mut pack = first.lib.execute(Request::Pack {
        group: "Work/Review".into(),
    })?;
    pack["skills"]["extra"] = json!({"SKILL.md":"extra"});
    pack["tags"]["Skill:review"] = json!(["docs"]);
    let merge = |review| {
        second.lib.execute(Request::Merge {
            group: "Synced/Review".into(),
            package: serde_json::from_value(pack.clone())?,
            review,
        })
    };
    for _ in 0..2 {
        let plan = merge(None)?;
        assert_eq!(plan["blocked"], json!([]));
        let next = merge(Some(plan["review"].as_str().unwrap().to_owned()))?;
        assert_eq!(next["inventory"]["items"].as_array().unwrap().len(), 3);
        assert_eq!(next["memberships"]["Synced"].as_object().unwrap().len(), 3);
        assert_eq!(
            next["memberships"]["Work/Review"]
                .as_object()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            next["catalog"]["labels"][second.source.join("review").to_str().unwrap()]["tags"],
            json!(["docs"])
        );
        assert_eq!(next["assignments"], json!([]));
    }
    Ok(())
}
#[test]
fn merge_revalidates_local_content_and_blocks_conflicts() -> Result<()> {
    let f = Fixture::new()?;
    let pack = f.lib.execute(Request::Pack {
        group: "Shared".into(),
    })?;
    let merge = |review| {
        f.lib.execute(Request::Merge {
            group: "Mirror".into(),
            package: serde_json::from_value(pack.clone())?,
            review,
        })
    };
    let review = merge(None)?["review"].as_str().unwrap().to_owned();
    fs::write(f.source.join("review/SKILL.md"), "local edit")?;
    assert!(merge(Some(review)).is_err());
    let plan = merge(None)?;
    assert_eq!(plan["blocked"].as_array().unwrap().len(), 1);
    assert!(merge(Some(plan["review"].as_str().unwrap().to_owned())).is_err());
    assert!(f.lib.execute(Request::Scan)?["memberships"]["Mirror"].is_null());
    Ok(())
}
