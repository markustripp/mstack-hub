use super::*;

fn caller(iss: &str, sub: &str) -> AuditParts {
    let (mut parts, _) = ::http::Request::new(()).into_parts();
    parts.extensions.insert(Caller {
        iss: iss.into(),
        sub: sub.into(),
        role: None,
        client_id: None,
    });
    AuditParts(parts)
}

fn admin() -> AuditParts {
    caller("local", "root")
}
fn owner() -> AuditParts {
    caller("local", "maker")
}

async fn fixture() -> Result<Hub> {
    let db = crate::kit::db::test_db(crate::MIGRATIONS).await?;
    let mut conn = db.acquire().await?;
    for (iss, sub, role) in [
        ("local", "root", Role::Admin),
        ("local", "maker", Role::Editor),
        ("local", "other", Role::Editor),
        ("partner", "maker", Role::Editor),
    ] {
        members::upsert_member(&mut conn, iss, sub, role, "", "test").await?;
    }
    drop(conn);
    let hub = Hub {
        db,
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
    Ok(hub)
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
    let hub = fixture().await?;
    let resource = "https://offers.example/mcp";
    let save = |status: &str| {
        Parameters(
            serde_json::from_value(json!({
                "slug":"offers","name":"Offers","kind":"mcp","mcp_resource":resource,"status":status
            }))
            .unwrap(),
        )
    };
    assert!(hub.app_upsert(owner(), save("live")).await.is_err());
    let Json(draft) = hub.app_upsert(owner(), save("draft")).await?;
    assert_eq!(draft.my_role.as_deref(), Some("admin"));
    assert!(
        effective_role_for_resource(&mut *hub.db.acquire().await?, "local", "maker", resource)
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
    let catalog = || {
        Parameters(AppsListParams {
            include_setup: true,
            visibility: None,
            kind: None,
            tag: None,
        })
    };
    let Json(private) = hub.apps_list(caller("partner", "maker"), catalog()).await?;
    assert!(private.apps.is_empty());
    assert!(private.setup.unwrap().accessible_apps.is_empty());
    let Json(own) = hub.apps_list(owner(), catalog()).await?;
    assert_eq!(own.apps[0].my_role.as_deref(), Some("admin"));
    assert_eq!(own.setup.unwrap().accessible_apps[0].slug, "offers");
    let mut changed = save("live");
    changed.0.health_url = "https://other.example/health".into();
    assert!(hub.app_upsert(owner(), changed).await.is_err());
    assert_eq!(
        effective_role_for_resource(&mut *hub.db.acquire().await?, "local", "maker", resource)
            .await?
            .1
            .as_deref(),
        Some("admin")
    );
    let _ = hub.app_publish(admin(), publish("public")).await?;
    assert!(
        effective_role(&mut *hub.db.acquire().await?, "partner", "maker", "offers")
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
        effective_role_for_resource(&mut *hub.db.acquire().await?, "local", "maker", resource)
            .await?
            .1
            .as_deref(),
        Some("admin")
    );
    assert!(hub.member_revoke(admin(), revoke("maker")).await.is_err());

    let Json(request) = hub
        .access_request_create(
            caller("local", "other"),
            Parameters(AccessRequestCreateParams {
                app_slug: "offers".into(),
                requested_role: "admin".into(),
                reason: String::new(),
                requester_label: String::new(),
            }),
        )
        .await?;
    let _ = hub
        .app_delete(
            admin(),
            Parameters(SlugParams {
                slug: "offers".into(),
            }),
        )
        .await?;
    let status: String = sqlx::query_scalar("SELECT status FROM access_requests WHERE id = $1")
        .bind(request.id)
        .fetch_one(&hub.db)
        .await?;
    assert_eq!(status, "denied");
    Ok(())
}

#[tokio::test]
async fn ownership_is_transferable_only_to_active_members_and_audited() -> Result<()> {
    let hub = fixture().await?;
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
        effective_role(&mut *hub.db.acquire().await?, "local", "maker", "offers")
            .await?
            .is_none()
    );
    assert_eq!(
        effective_role(&mut *hub.db.acquire().await?, "partner", "maker", "offers")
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
    let mut audit = sqlx::query_scalar::<_, String>(
        "SELECT detail FROM audit_log WHERE action='app_transfer_ownership'",
    )
    .fetch_all(&hub.db)
    .await?
    .into_iter();
    let detail: serde_json::Value = serde_json::from_str(&audit.next().unwrap())?;
    assert_eq!(detail["from"]["iss"], "local");
    assert_eq!(detail["to"]["iss"], "partner");
    assert!(audit.next().is_none());
    Ok(())
}

#[tokio::test]
async fn suspend_before_handover_and_keep_last_active_admin() -> Result<()> {
    let hub = fixture().await?;
    assert!(
        hub.member_suspend(admin(), suspend("root", true))
            .await
            .is_err()
    );
    let _ = hub.member_suspend(admin(), suspend("maker", true)).await?;
    assert!(hub.my_setup(owner()).await.is_err());
    let Json(list) = hub.members_list(admin()).await?;
    let suspended: Vec<_> = list.members.iter().filter(|m| m.suspended).collect();
    assert_eq!(suspended.len(), 1);
    assert_eq!((&*suspended[0].iss, &*suspended[0].sub), ("local", "maker"));
    assert!(
        effective_role(&mut *hub.db.acquire().await?, "local", "maker", "offers")
            .await?
            .is_none()
    );
    assert!(hub.member_revoke(admin(), revoke("maker")).await.is_err());
    let _ = hub
        .app_transfer_ownership(admin(), transfer("local", "other"))
        .await?;
    let _ = hub.member_revoke(admin(), revoke("maker")).await?;
    members::upsert_member(
        &mut *hub.db.acquire().await?,
        "local",
        "extra",
        Role::Admin,
        "",
        "test",
    )
    .await?;
    let (a, b) = tokio::join!(
        hub.member_suspend(admin(), suspend("extra", true)),
        hub.member_suspend(caller("local", "extra"), suspend("root", true)),
    );
    assert_ne!(a.is_ok(), b.is_ok());
    let remaining = if a.is_ok() { "root" } else { "extra" };
    assert!(
        hub.member_revoke(caller("local", remaining), revoke(remaining))
            .await
            .is_err()
    );
    assert_eq!(
        effective_role(&mut *hub.db.acquire().await?, "local", "other", "offers")
            .await?
            .as_deref(),
        Some("admin")
    );
    Ok(())
}

#[tokio::test]
async fn external_services_and_ambiguous_endpoints_never_issue_owner_claims() -> Result<()> {
    let hub = fixture().await?;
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
        effective_role_for_resource(&mut *hub.db.acquire().await?, "local", "root", resource)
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
    Ok(())
}

#[tokio::test]
async fn guided_review_is_private_and_never_grants_access_or_replaces_a_live_version() -> Result<()>
{
    let hub = fixture().await?;
    let Json(draft) = hub
        .create_app_prompt(
            owner(),
            Parameters(serde_json::from_value(json!({
                "name":"Sales","description":"Compare orders","mode":"business"
            }))?),
        )
        .await?;
    assert!(draft.registered_draft);
    assert!(!draft.prompt.contains("app_upsert"));
    let other = || caller("partner", "maker");
    let slug = || {
        Parameters(SlugParams {
            slug: "sales".into(),
        })
    };
    let pr = "https://git.example/team/apps/pull/42";
    let update = |stage: &str, url: &str, revision: &str| {
        Parameters(
            serde_json::from_value(json!({
                "slug":"sales", "stage":stage, "pull_request":url, "revision":revision
            }))
            .unwrap(),
        )
    };
    assert!(
        hub.app_development_update(other(), update("in_review", pr, ""))
            .await
            .is_err()
    );
    assert!(
        hub.app_development_update(owner(), update("in_review", "javascript:alert(1)", ""))
            .await
            .is_err()
    );
    hub.app_development_update(owner(), update("in_review", pr, ""))
        .await?;
    assert!(
        hub.app_development_update(owner(), update("merged", pr, ""))
            .await
            .is_err()
    );
    assert!(
        hub.app_development_update(admin(), update("merged", "https://git.example/pull/2", ""))
            .await
            .is_err()
    );
    hub.app_development_update(admin(), update("merged", pr, ""))
        .await?;
    hub.app_development_update(admin(), update("deployment_failed", pr, ""))
        .await?;
    let sha = "a".repeat(40);
    hub.app_development_update(admin(), update("deployed", pr, &sha))
        .await?;
    let Json(detail) = hub.app_get(owner(), slug()).await?;
    assert_eq!(detail.app.status, "draft");
    assert_eq!(detail.app.visibility, "private");
    let params = serde_json::from_value(json!({
        "slug":"sales", "name":"Sales","kind":"mcp","visibility":"public",
        "status":"live","mcp_resource":"https://sales.example/mcp"
    }))?;
    hub.app_upsert(admin(), Parameters(params)).await?;
    hub.app_development_update(
        owner(),
        update("in_review", "https://git.example/team/apps/pull/43", ""),
    )
    .await?;
    let Json(detail) = hub.app_get(other(), slug()).await?;
    assert!(detail.development.is_none());
    assert!(!detail.app.has_access);
    assert_eq!(detail.app.status, "live");
    let Json(detail) = hub.app_get(owner(), slug()).await?;
    let dev = detail.development.unwrap();
    assert_eq!(dev.stage, Stage::InReview);
    assert_eq!(dev.deployed_revision, Some(sha));
    Ok(())
}

#[tokio::test]
async fn infrastructure_access_follows_bundle_assignment_and_revocation() -> Result<()> {
    let mut hub = fixture().await?;
    hub.base_url = "https://hub.example.org".into();
    let prompt = |mode: Option<&str>| {
        Parameters(
            serde_json::from_value(json!({
                "name":"Reporting", "description":"Daily totals", "register_draft":false,
                "mode":mode, "components":["mcp"]
            }))
            .unwrap(),
        )
    };
    let service = || prompt(Some("infrastructure"));
    let assign = |bundles: Vec<&str>| {
        Parameters(
            serde_json::from_value(json!({
                "sub":"maker", "bundles":bundles
            }))
            .unwrap(),
        )
    };
    assert!(hub.my_setup(admin()).await?.0.can_create_infrastructure);
    assert!(!hub.my_setup(owner()).await?.0.can_create_infrastructure);
    assert!(hub.create_app_prompt(owner(), service()).await.is_err());
    let Json(default) = hub.create_app_prompt(owner(), prompt(None)).await?;
    assert!(default.prompt.contains("mstack-prototype"));
    hub.bundle_upsert(
        admin(),
        Parameters(serde_json::from_value(json!({
            "slug":"mstack-infrastructure","name":"Infrastructure","apps":[]
        }))?),
    )
    .await?;
    hub.user_bundles_set(admin(), assign(vec!["mstack-infrastructure"]))
        .await?;
    assert!(hub.my_setup(owner()).await?.0.can_create_infrastructure);
    let Json(infrastructure) = hub.create_app_prompt(owner(), service()).await?;
    assert_eq!(infrastructure.components, ["mcp", "internal-app"]);
    for prompt in [default.prompt, infrastructure.prompt] {
        assert!(
            prompt
                .lines()
                .next()
                .unwrap()
                .contains("MSTACK_DESIGN_URL=https://hub.example.org")
        );
    }
    assert!(
        hub.create_app_prompt(caller("partner", "maker"), service())
            .await
            .is_err()
    );
    hub.user_bundles_set(admin(), assign(vec![])).await?;
    assert!(hub.create_app_prompt(owner(), service()).await.is_err());
    Ok(())
}

#[tokio::test]
async fn only_admin_can_approve_over_a_current_deny() -> Result<()> {
    let hub = fixture().await?;
    sqlx::query(
        "INSERT INTO access_requests (id,iss,sub,app_slug,requested_role,status,created_at)
                 VALUES ('req','local','other','offers','editor','pending','now')",
    )
    .execute(&hub.db)
    .await?;
    let _ = hub
        .grant_set(
            admin(),
            Parameters(serde_json::from_value(json!({
                "app_slug":"offers","sub":"other","effect":"deny"
            }))?),
        )
        .await?;
    let approve = |actor| {
        hub.access_request_resolve(
            actor,
            Parameters(AccessRequestResolveParams {
                request_id: "req".into(),
                decision: "approve".into(),
                note: String::new(),
                expires_in_hours: None,
            }),
        )
    };
    assert!(approve(owner()).await.is_err());
    let effect = || {
        sqlx::query_scalar::<_, String>(
            "SELECT effect FROM grants WHERE app_slug='offers' AND sub='other'",
        )
        .fetch_one(&hub.db)
    };
    assert_eq!(effect().await?, "deny");
    let _ = approve(admin()).await?;
    assert_eq!(effect().await?, "allow");
    Ok(())
}

#[tokio::test]
async fn losing_admin_access_cancels_only_the_issuers_open_invites() -> Result<()> {
    let hub = fixture().await?;
    for iss in ["local", "partner"] {
        members::upsert_member(
            &mut *hub.db.acquire().await?,
            iss,
            "extra",
            Role::Admin,
            "",
            "test",
        )
        .await?;
    }
    let issue = |iss| {
        hub.invite_create(
            caller(iss, "extra"),
            Parameters(InviteCreateParams {
                role: "admin".into(),
                label: String::new(),
                ttl_hours: None,
                bundles: vec![],
            }),
        )
    };
    let redeem = |token| {
        hub.invite_redeem(
            caller("local", "new"),
            Parameters(InviteRedeemParams { token }),
        )
    };
    let partner = issue("partner").await?.0;
    let first = issue("local").await?.0;
    let _ = hub.member_suspend(admin(), suspend("extra", true)).await?;
    let _ = hub.member_suspend(admin(), suspend("extra", false)).await?;
    assert!(redeem(first.token).await.is_err());
    let second = issue("local").await?.0;
    let _ = hub.member_revoke(admin(), revoke("extra")).await?;
    assert!(redeem(second.token).await.is_err());
    assert_eq!(redeem(partner.token).await?.0.role, "admin");
    Ok(())
}

#[tokio::test]
async fn upgrade_discards_unattributable_invites_even_when_subjects_match() -> Result<()> {
    use crate::{MIGRATIONS, kit::db};
    let pool = db::test_db(&MIGRATIONS[..3]).await?;
    let mut conn = pool.acquire().await?;
    members::upsert_member(&mut conn, "partner", "same", Role::Admin, "", "cli").await?;
    let (_, legacy) = members::create_invite(&mut conn, Role::Admin, "", 24, "same").await?;
    let (_, cli) = members::create_invite(&mut conn, Role::Admin, "", 24, "cli").await?;
    db::migrate(&pool, MIGRATIONS).await?;
    let invites = members::list_open_invites(&mut conn).await?;
    assert_eq!(invites.len(), 1);
    let remaining: String = sqlx::query_scalar("SELECT token_hash FROM invites")
        .fetch_one(&mut *conn)
        .await?;
    assert_ne!(remaining, members::hash_token(&legacy));
    assert_eq!(remaining, members::hash_token(&cli));
    Ok(())
}
