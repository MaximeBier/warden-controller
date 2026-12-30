//! The emojis of the Discord server itself: `:name:` in a name or in the chat
//! shows the one that somebody added there. Discord only draws it with its number.

use super::{home::Home, rest::Problem};
use serde_json::Value;
use std::{collections::HashMap, convert::Infallible, sync::Arc, time::Duration};
use tokio::time::sleep;

/// Until those that were added or taken away are looked for.
const LOOK_AGAIN: Duration = Duration::from_secs(600);

/// What Discord wants for each name.
pub type Emojis = HashMap<String, String>;

/// Without them, their names show as they are written.
pub async fn keep(home: &Home) -> Infallible {
    loop {
        let wait = match home.rest.get(&format!("/guilds/{}/emojis", home.guild)).await {
            Ok(list) => {
                if let Ok(mut emojis) = home.emojis.lock() {
                    *emojis = Arc::new(read(&list));
                }
                LOOK_AGAIN
            }
            Err(Problem::Wait(time)) => time.max(LOOK_AGAIN),
            Err(e) => {
                tracing::info!("Discord: the emojis of the server are not known: {e}");
                LOOK_AGAIN
            }
        };
        sleep(wait).await;
    }
}

/// Those that anybody may use. Nothing else than a name and a number gets into a line.
fn read(list: &Value) -> Emojis {
    let emoji = |e: &Value| {
        let (name, id) = (e["name"].as_str()?, e["id"].as_str()?);
        let free = e["available"] != false && e["roles"].as_array().is_none_or(Vec::is_empty);
        let plain = !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        let number = !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
        let moves = if e["animated"] == true { "a" } else { "" };
        (free && plain && number).then(|| (name.to_owned(), format!("<{moves}:{name}:{id}>")))
    };
    list.as_array().into_iter().flatten().filter_map(emoji).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_emojis_that_anybody_may_use() {
        let list = json!([
            { "id": "7", "name": "my_car", "roles": [], "animated": false, "available": true },
            { "id": "8", "name": "Wave", "animated": true },
            { "id": "9", "name": "lost", "available": false },
            { "id": "10", "name": "vip", "roles": ["3"] },
            { "id": "11> @everyone", "name": "bad" },
            { "id": "12", "name": "b:ad>" },
            { "id": null, "name": "🔥" },
        ]);
        let known = [("my_car", "<:my_car:7>"), ("Wave", "<a:Wave:8>")];
        assert_eq!(read(&list), known.map(|(name, shown)| (name.to_owned(), shown.to_owned())).into());
        assert!(read(&Value::Null).is_empty());
    }
}
