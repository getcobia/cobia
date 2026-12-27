// SPDX-License-Identifier: AGPL-3.0-or-later

use serde_json::json;

use super::test_support::{Fixture, user};
use crate::automation::media::{AddMediaKind, Offer};
use crate::automation::sources::Release;

const LIBRARIES: &str = "[[library]]\nname = 'Manga'\npath = 'manga'\nkind = 'books'\nmanaged = true\n
[[library]]\nname = 'Novels'\npath = 'novels'\nkind = 'books'\n
[[library]]\nname = 'Music'\npath = 'music'\nkind = 'music'\nmanaged = true";

fn offer(link: &str) -> Offer {
    Offer {
        kind: AddMediaKind::Book,
        title: "Moon Ferry".into(),
        year: Some(2026),
        poster: None,
        overview: None,
        release: Release {
            title: "Moon Ferry v01 (Digital)".into(),
            source: "feed".into(),
            link: link.into(),
            info_hash: None,
            size: Some(12),
            seeders: None,
            leechers: None,
            published: None,
            page: None,
            categories: Vec::new(),
        },
    }
}

fn ask(id: &str, library: &str) -> String {
    format!("mutation {{ requestMedia(input: {{id: {id:?}, library: {library:?}}}) {{ id }} }}")
}

#[tokio::test]
async fn only_what_a_source_offered_can_be_asked_for_and_once() {
    let fixture = Fixture::new(LIBRARIES, reqwest::Client::new()).await;
    fixture.state.automation.offers.keep([
        ("ferry".to_string(), offer("http://127.0.0.1:9/1.torrent")),
        ("other".to_string(), offer("http://127.0.0.1:9/2.torrent")),
    ]);
    let mut owner = user(false);
    owner.permissions.request_limit = 1;

    let refused = async |owner: &crate::auth::User, id: &str, library: &str| {
        fixture.execute(owner.clone(), ask(id, library)).await.errors.pop().map(|e| e.message).unwrap_or_default()
    };
    assert!(refused(&owner, "made-up", "Manga").await.contains("look it up again"));
    assert!(refused(&owner, "ferry", "Music").await.contains("doesn't match"));
    assert!(refused(&owner, "ferry", "Novels").await.contains("isn't a managed library"));
    assert_eq!(refused(&owner, "ferry", "Manga").await, "");
    assert!(refused(&owner, "other", "Manga").await.contains("that's the limit"));
    assert!(refused(&user(true), "ferry", "Manga").await.contains("already asked"));

    owner.permissions.request = false;
    assert!(!refused(&owner, "other", "Manga").await.is_empty());

    let res = fixture
        .execute(
            user(true),
            "{ requests { name kind library state provider release { title source size } download { state } } }",
        )
        .await;
    assert!(res.errors.is_empty(), "{:?}", res.errors);
    assert_eq!(
        res.data.into_json().unwrap()["requests"],
        json!([{
            "name": "Moon Ferry", "kind": "BOOK", "library": "Manga", "state": "PENDING", "provider": null,
            "release": {"title": "Moon Ferry v01 (Digital)", "source": "feed", "size": 12}, "download": null,
        }])
    );
    let told: Vec<(i64, String)> =
        sqlx::query_as("SELECT user_id, title FROM notifications").fetch_all(&fixture.state.db).await.unwrap();
    assert_eq!(told, [(1, "owner requested Moon Ferry".to_string())]);
    fixture.close().await;
}

#[tokio::test]
async fn a_download_that_cannot_start_leaves_the_request_to_be_decided() {
    let fixture = Fixture::new(LIBRARIES, reqwest::Client::new()).await;
    fixture.state.automation.offers.keep([("ferry".to_string(), offer("http://127.0.0.1:9/1.torrent"))]);
    let res = fixture.execute(user(false), ask("ferry", "Manga")).await;
    let id = res.data.into_json().unwrap()["requestMedia"]["id"].as_i64().unwrap();

    let approve = format!("mutation {{ approveRequest(id: {id}) {{ id }} }}");
    let failed = fixture.execute(user(true), approve).await.errors.pop().unwrap().message;
    assert!(failed.contains("127.0.0.1"), "{failed}");
    let left: (String, Option<i64>, Option<i64>) =
        sqlx::query_as("SELECT state, decided_at, download_id FROM requests")
            .fetch_one(&fixture.state.db)
            .await
            .unwrap();
    assert_eq!(left, ("pending".to_string(), None, None));
    fixture.close().await;
}
