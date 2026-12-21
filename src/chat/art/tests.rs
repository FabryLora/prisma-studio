use super::*;
use serde_json::json;

#[test]
fn provider_identity_and_native_emotes() {
    let tw = Style::twitch(
        Some("broadcaster/1,subscriber/24"),
        Some("#B169FF"),
        Some("25:2-6"),
        Some("Ana"),
        "ñ Kappa",
    );
    assert_eq!(tw.badges.len(), 2);
    assert_eq!(tw.display, "Ana");
    assert!(tw.emotes["Kappa"].contains("/25/"));
    let kick = Style::kick(
        &json!({"sender":{"identity":{"color":"#EE7733","badges":[{"type":"subscriber","count":26},{"type":"moderator"}]}}}),
    );
    assert_eq!(kick.badges[0], ("subscriber".into(), "26".into()));
    assert!(kick.color.is_some());
    assert_eq!(kick_code("[emote:123:Smile]").unwrap().0, "Smile");
    assert!(kick_code("[emote:../../:evil]").is_none());
    let yt = Style::youtube(
        &json!({"authorDetails":{"isChatModerator":true,"isVerified":true,"isChatSponsor":false}}),
    );
    assert_eq!(yt.badges.len(), 2);
}
#[test]
fn emote_aliases_and_channel_overrides() {
    let alt = catalog(
        &json!({"emote_set":{"emotes":[{"id":"abc","name":"alias"},{"id":"../../","name":"bad"}]}}),
        "7tv",
    );
    assert_eq!(alt.len(), 1);
    assert_eq!(alt["alias"], "https://cdn.7tv.app/emote/abc/2x.webp");
    assert!(
        catalog(&json!({"sharedEmotes":[{"code":"Wave","id":"ok"}]}), "bttv")["Wave"]
            .ends_with("/ok/2x")
    );
    assert!(catalog(&json!([{"id":35,"code":"Hey"}]), "ffz")["Hey"].contains("/35/"));
    assert!(endpoints("Twitch", "abc?private").is_empty());
}
#[test]
#[ignore = "Consultas públicas de solo lectura a los catálogos y CDN"]
fn public_chat_media() {
    let map = load_codes("", "");
    let mut images = super::super::images::Images::default();
    for prefix in [
        "https://cdn.7tv.app/",
        "https://cdn.betterttv.net/emote/",
        "https://cdn.betterttv.net/frankerfacez_emote/",
    ] {
        let mut codes: Vec<_> = map.values().filter(|u| u.starts_with(prefix)).collect();
        codes.sort();
        println!("{prefix} · {} códigos", codes.len());
        assert!(!codes.is_empty());
        assert!(codes.iter().take(4).any(|u| images.check_url(u)));
    }
    assert!(images.check_url("https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/2.0"));
    assert!(images.check_url(
        "https://files.kick.com/channel_subscriber_badges/97968/conversion/original-fullsize.png"
    ));
    assert!(images.check_url("https://files.kick.com/emotes/37226/fullsize"));
    assert!(!load_codes("Kick", "676").is_empty());
    assert!(!load_codes("Twitch", "71092938").is_empty());
}
