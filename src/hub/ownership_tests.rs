use super::*;

fn caller(iss: &str, sub: &str) -> Extension<Parts> {
    let (mut parts, _) = ::http::Request::new(()).into_parts();
    parts.extensions.insert(Caller {
        iss: iss.into(),
        sub: sub.into(),
        role: None,
        client_id: None,
    });
    Extension(parts)
}

fn admin() -> Extension<Parts> {
    caller("local", "root")
}
fn owner() -> Extension<Parts> {
    caller("local", "maker")
}

async fn fixture() -> Result<(Hub, Connection)> {
    let (db, data_dir) = super::tests::test_db().await;
    let conn = db.connect()?;
    for (iss, sub, role) in [
        ("local", "root", Role::Admin),
        ("local", "maker", Role::Editor),
        ("local", "other", Role::Editor),
        ("partner", "maker", Role::Editor),
    ] {
        members::upsert_member(&conn, iss, sub, role, "", "test").await?;
    }
    let hub = Hub {
        db,
        data_dir,
        base_url: "local".into(),
        internal_secret: String::new(),
        skills: None,
    };
    let Json(result) = hub
        .create_app_prompt(
            owner(),
            Parameters(serde_json::from_value(json!({
                "name":"Offers", "description":"Weekly offers", "kind":"mcp"
            }))?),
        )
        .await?;
    assert!(result.registered_draft);
    Ok((hub, conn))
}

fn transfer(iss: &str, sub: &str) -> Parameters<TransferOwnershipParams> {
    Parameters(TransferOwnershipParams {
        slug: "offers".into(),
        iss: Some(iss.into()),
        sub: sub.into(),
    })
}
fn revoke(sub: &str) -> Parameters<MemberRevokeParams> {
    Parameters(MemberRevokeParams {
        iss: None,
        sub: sub.into(),
    })
}
fn suspend(sub: &str, suspended: bool) -> Parameters<MemberSuspensionParams> {
    Parameters(MemberSuspensionParams {
        iss: None,
        sub: sub.into(),
        suspended,
    })
}

#[tokio::test]
async fn owner_access_survives_publication_and_bundle_removal() -> Result<()> {
    let (hub, conn) = fixture().await?;
    let resource = "https://offers.example/mcp";
    let save =
        |status: &str| {
            Parameters(serde_json::from_value(json!({
        "slug":"offers","name":"Offers","kind":"mcp","mcp_resource":resource,"status":status
    })).unwrap())
        };
    assert!(hub.app_upsert(owner(), save("live")).await.is_err());
    let Json(draft) = hub.app_upsert(owner(), save("draft")).await?;
    assert_eq!(draft.my_role.as_deref(), Some("admin"));
    assert!(
        effective_role_for_resource(&conn, "local", "maker", resource)
            .await?
            .1
            .is_none()
    );
    assert!(
        hub.app_publish(
            owner(),
            Parameters(AppPublishParams {
                slug: "offers".into(),
                visibility: "public".into(),
                status: None
            })
        )
        .await
        .is_err()
    );
    let publish = |visibility: &str| {
        Parameters(AppPublishParams {
            slug: "offers".into(),
            visibility: visibility.into(),
            status: Some("live".into()),
        })
    };
    let _ = hub.app_publish(admin(), publish("private")).await?;
    let mut changed = save("live");
    changed.0.health_url = "https://other.example/health".into();
    assert!(hub.app_upsert(owner(), changed).await.is_err());
    assert_eq!(
        effective_role_for_resource(&conn, "local", "maker", resource)
            .await?
            .1
            .as_deref(),
        Some("admin")
    );
    let _ = hub.app_publish(admin(), publish("public")).await?;
    assert!(
        effective_role(&conn, "partner", "maker", "offers")
            .await?
            .is_none()
    );
    let _ = hub
        .user_bundles_set(
            admin(),
            Parameters(serde_json::from_value(json!({"sub":"maker","bundles":[]}))?),
        )
        .await?;
    for effect in ["allow", "deny"] {
        assert!(
            hub.grant_set(
                admin(),
                Parameters(serde_json::from_value(json!({
                    "app_slug":"offers","sub":"maker","effect":effect,"role":"viewer"
                }))?)
            )
            .await
            .is_err()
        );
    }
    let Json(setup) = hub.my_setup(owner()).await?;
    assert_eq!(setup.hub_role.as_deref(), Some("editor"));
    assert_eq!(setup.accessible_apps[0].role.as_deref(), Some("admin"));
    assert_eq!(
        effective_role_for_resource(&conn, "local", "maker", resource)
            .await?
            .1
            .as_deref(),
        Some("admin")
    );
    assert!(hub.member_revoke(admin(), revoke("maker")).await.is_err());
    std::fs::remove_dir_all(hub.data_dir)?;
    Ok(())
}

#[tokio::test]
async fn ownership_is_transferable_only_to_active_members_and_audited() -> Result<()> {
    let (hub, conn) = fixture().await?;
    assert!(
        hub.app_transfer_ownership(caller("partner", "maker"), transfer("local", "other"))
            .await
            .is_err()
    );
    assert!(
        hub.app_transfer_ownership(owner(), transfer("isolated", "maker"))
            .await
            .is_err()
    );
    let _ = hub.member_suspend(admin(), suspend("other", true)).await?;
    assert!(
        hub.app_transfer_ownership(owner(), transfer("local", "other"))
            .await
            .is_err()
    );
    let _ = hub.member_suspend(admin(), suspend("other", false)).await?;
    let _ = hub
        .app_transfer_ownership(owner(), transfer("partner", "maker"))
        .await?;
    assert!(
        effective_role(&conn, "local", "maker", "offers")
            .await?
            .is_none()
    );
    assert_eq!(
        effective_role(&conn, "partner", "maker", "offers")
            .await?
            .as_deref(),
        Some("admin")
    );
    assert!(
        hub.app_transfer_ownership(owner(), transfer("local", "other"))
            .await
            .is_err()
    );
    let _ = hub.member_revoke(admin(), revoke("maker")).await?;
    let mut audit = conn
        .query(
            "SELECT detail FROM audit_log WHERE action='app_transfer_ownership'",
            (),
        )
        .await?;
    let detail: serde_json::Value =
        serde_json::from_str(&audit.next().await?.unwrap().get::<String>(0)?)?;
    assert_eq!(detail["from"]["iss"], "local");
    assert_eq!(detail["to"]["iss"], "partner");
    assert!(audit.next().await?.is_none());
    std::fs::remove_dir_all(hub.data_dir)?;
    Ok(())
}

#[tokio::test]
async fn suspend_before_handover_and_keep_last_active_admin() -> Result<()> {
    let (hub, conn) = fixture().await?;
    assert!(
        hub.member_suspend(admin(), suspend("root", true))
            .await
            .is_err()
    );
    let _ = hub.member_suspend(admin(), suspend("maker", true)).await?;
    assert!(hub.my_setup(owner()).await.is_err());
    assert!(
        effective_role(&conn, "local", "maker", "offers")
            .await?
            .is_none()
    );
    assert!(hub.member_revoke(admin(), revoke("maker")).await.is_err());
    let _ = hub
        .app_transfer_ownership(admin(), transfer("local", "other"))
        .await?;
    let _ = hub.member_revoke(admin(), revoke("maker")).await?;
    members::upsert_member(&conn, "local", "extra", Role::Admin, "", "test").await?;
    let _ = hub.member_suspend(admin(), suspend("extra", true)).await?;
    assert!(hub.member_revoke(admin(), revoke("root")).await.is_err());
    assert_eq!(
        effective_role(&conn, "local", "other", "offers")
            .await?
            .as_deref(),
        Some("admin")
    );
    std::fs::remove_dir_all(hub.data_dir)?;
    Ok(())
}

#[tokio::test]
async fn external_services_and_ambiguous_endpoints_never_issue_owner_claims() -> Result<()> {
    let (hub, conn) = fixture().await?;
    let resource = "https://external.example/mcp";
    let Json(external) = hub
        .app_upsert(
            admin(),
            Parameters(serde_json::from_value(json!({
                "slug":"external","name":"SaaS","kind":"external-mcp","visibility":"public",
                "roles":["external"],"mcp_resource":resource
            }))?),
        )
        .await?;
    assert!(external.my_role.is_none());
    assert!(
        effective_role_for_resource(&conn, "local", "root", resource)
            .await?
            .1
            .is_none()
    );
    let create = |slug: &str| {
        Parameters(
            serde_json::from_value(json!({
                "slug":slug,"name":"API","kind":"mcp","visibility":"private","status":"live",
                "mcp_resource":"https://internal.example/mcp"
            }))
            .unwrap(),
        )
    };
    let _ = hub.app_upsert(admin(), create("first")).await?;
    assert!(hub.app_upsert(admin(), create("duplicate")).await.is_err());
    std::fs::remove_dir_all(hub.data_dir)?;
    Ok(())
}
