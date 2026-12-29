//! Lecture du widget public Discord. Aucune donnée de compte.
use serde::Deserialize;

pub fn guild_id(raw: &str) -> Option<&str> {
    let s = raw.trim();
    let id = if let Some(path) = s.strip_prefix("https://discord.com/channels/") { path.split('/').next()? } else { s };
    ((15..=20).contains(&id.len()) && id.bytes().all(|c| c.is_ascii_digit()) && id.parse::<u64>().is_ok_and(|n| n > 0)).then_some(id)
}

#[derive(Deserialize, Debug)]
pub struct Guild {
    pub id: String,
    pub name: String,
    pub presence_count: u32,
    pub channels: Vec<Channel>,
    pub members: Vec<Member>,
}
#[derive(Deserialize, Debug)]
pub struct Channel {
    pub id: String,
    pub name: String,
    #[serde(default)]
    position: i32,
}
#[derive(Deserialize, Debug)]
pub struct Member {
    pub username: String,
    pub channel_id: Option<String>,
}

pub fn parse(data: &[u8], id: &str, favorites: &str) -> Option<Guild> {
    let mut g: Guild = serde_json::from_slice(data).ok()?;
    if g.id != id || guild_id(id) != Some(id) {
        return None;
    }
    g.channels.retain(|c| guild_id(&c.id) == Some(c.id.as_str()));
    g.channels.sort_by_key(|c| (!g.members.iter().any(|m| m.channel_id.as_ref() == Some(&c.id)), c.position));
    let names: Vec<_> = favorites.split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect();
    g.members.sort_by_key(|m| !names.contains(&m.username.to_lowercase()));
    Some(g)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn server_links() {
        assert_eq!(guild_id("https://discord.com/channels/123456789012345678/234567890123456789"), Some("123456789012345678"));
        for bad in
            ["", "1234", "123456789012345678?x", "https://discord.com.evil/channels/123456789012345678", "https://discord.gg/example"]
        {
            assert_eq!(guild_id(bad), None);
        }
    }
    #[test]
    fn public_widget() {
        let json=br#"{"id":"123456789012345678","name":"Club","presence_count":200,"members":[{"username":"Max"},{"username":"Lou","channel_id":"123456789012345679"}],"channels":[{"name":"Empty","id":"123456789012345680"},{"name":"Chat","id":"123456789012345679"},{"name":"Invalid","id":"../"}]}"#;
        let g = parse(json, "123456789012345678", "Sam, lou").unwrap();
        assert_eq!(g.members[0].username, "Lou");
        assert_eq!(g.channels.len(), 2);
        assert_eq!(g.channels[0].name, "Chat");
        assert_eq!(g.presence_count, 200);
        assert!(parse(json, "123456789012345679", "").is_none());
    }
}
