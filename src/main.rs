use anyhow::{anyhow, Context, Result};
use clap::Parser;
use colored::Colorize;
use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Parser)]
#[command(
    name = "gsesg-v3",
    about = "Goldberg Steam Emulator Settings Generator v3\nGenerates a complete steam_settings folder for any Steam game.",
    version = "3.0.0"
)]
struct Cli {
    /// Steam App ID (e.g. 1465360) or game name (e.g. "SnowRunner")
    query: String,

    /// Output directory. Defaults to "<GameName> (<AppID>)"
    #[arg(short, long)]
    output: Option<PathBuf>,

    /// Username to put in configs.user.ini (overrides the templates/ value)
    #[arg(long)]
    username: Option<String>,

    /// SteamID64 to put in configs.user.ini (overrides the templates/ value)
    #[arg(long)]
    steamid: Option<String>,

    /// Language to put in configs.user.ini, e.g. "english" (overrides the templates/ value)
    #[arg(long)]
    language: Option<String>,

    /// IP country reported in configs.user.ini, e.g. "US" (overrides the templates/ value)
    #[arg(long)]
    ip_country: Option<String>,

    /// Skip downloading achievement images
    #[arg(long)]
    no_images: bool,

    /// Skip achievements entirely
    #[arg(long)]
    no_achievements: bool,

    /// Set unlock_all=1 in configs.app.ini (unlock every DLC)
    #[arg(long)]
    unlock_all_dlc: bool,

    /// Use the experimental gbe_fork DLLs instead of the regular ones
    /// (never copies steamclient64.dll / steamclient.dll either way)
    #[arg(long)]
    experimental: bool,

    /// Path to the game's steam_api64.dll, used to extract steam_interfaces.txt
    #[arg(long)]
    steam_api: Option<PathBuf>,

    /// Steam Web API key (get one at https://steamcommunity.com/dev/apikey).
    /// Can also be set via STEAM_API_KEY environment variable.
    #[arg(long, env = "STEAM_API_KEY")]
    api_key: String,
}

const TPL_MAIN_INI: &str = include_str!("../assets/configs.main.ini");
const TPL_OVERLAY_INI: &str = include_str!("../assets/configs.overlay.ini");
const TPL_USER_INI: &str = include_str!("../assets/configs.user.ini");
const TPL_APP_INI: &str = include_str!("../assets/configs.app.ini");
const FONT_ROBOTO: &[u8] = include_bytes!("../assets/fonts/Roboto-Medium.ttf");
const SOUND_ACHIEVEMENT: &[u8] = include_bytes!("../assets/sounds/overlay_achievement_notification.wav");
const SOUND_FRIEND: &[u8] = include_bytes!("../assets/sounds/overlay_friend_notification.wav");
const EMU_VERSION_TXT: &str = "release\n\nyou are currently using the 'release' version of the emulator\nuse 'gse_debug_switch.exe' if you want to use the 'debug' version";

struct Templates {
    main_ini: String,
    overlay_ini: String,
    user_ini: String,
    app_ini: String,
    font: Vec<u8>,
    sound_ach: Vec<u8>,
    sound_friend: Vec<u8>,
}

fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn templates_dir() -> PathBuf {
    exe_dir().join("templates")
}

fn load_templates() -> (Templates, bool) {
    let dir = templates_dir();
    let just_seeded = !dir.exists();

    if just_seeded {
        let _ = fs::create_dir_all(dir.join("fonts"));
        let _ = fs::create_dir_all(dir.join("sounds"));
        let _ = fs::write(dir.join("configs.main.ini"), TPL_MAIN_INI);
        let _ = fs::write(dir.join("configs.overlay.ini"), TPL_OVERLAY_INI);
        let _ = fs::write(dir.join("configs.user.ini"), TPL_USER_INI);
        let _ = fs::write(dir.join("configs.app.ini"), TPL_APP_INI);
        let _ = fs::write(dir.join("fonts").join("Roboto-Medium.ttf"), FONT_ROBOTO);
        let _ = fs::write(
            dir.join("sounds").join("overlay_achievement_notification.wav"),
            SOUND_ACHIEVEMENT,
        );
        let _ = fs::write(
            dir.join("sounds").join("overlay_friend_notification.wav"),
            SOUND_FRIEND,
        );
    }

    let read_str = |name: &str, default: &str| -> String {
        fs::read_to_string(dir.join(name)).unwrap_or_else(|_| default.to_string())
    };
    let read_bytes = |rel: &str, default: &[u8]| -> Vec<u8> {
        fs::read(dir.join(rel)).unwrap_or_else(|_| default.to_vec())
    };

    let tpl = Templates {
        main_ini: read_str("configs.main.ini", TPL_MAIN_INI),
        overlay_ini: read_str("configs.overlay.ini", TPL_OVERLAY_INI),
        user_ini: read_str("configs.user.ini", TPL_USER_INI),
        app_ini: read_str("configs.app.ini", TPL_APP_INI),
        font: read_bytes("fonts/Roboto-Medium.ttf", FONT_ROBOTO),
        sound_ach: read_bytes(
            "sounds/overlay_achievement_notification.wav",
            SOUND_ACHIEVEMENT,
        ),
        sound_friend: read_bytes(
            "sounds/overlay_friend_notification.wav",
            SOUND_FRIEND,
        ),
    };

    (tpl, just_seeded)
}

const GBE_RELEASE_API: &str = "https://api.github.com/repos/Detanup01/gbe_fork/releases/latest";
const GBE_ASSET_NAME: &str = "emu-win-release-vs26.7z";

fn gbe_release_dir() -> PathBuf {
    exe_dir().join("release")
}

async fn ensure_gbe_release(client: &Client) -> Result<PathBuf> {
    let dir = gbe_release_dir();
    let version_file = dir.join(".version");
    let dll_x64 = dir.join("regular").join("x64").join("steam_api64.dll");
    let dll_x86 = dir.join("regular").join("x86").join("steam_api.dll");

    let resp: Value = client
        .get(GBE_RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .context("fetching gbe_fork latest release info")?
        .json()
        .await
        .context("parsing gbe_fork release JSON")?;

    let latest_tag = resp
        .get("tag_name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("gbe_fork release response has no tag_name"))?
        .to_string();

    let already_current = dll_x64.exists()
        && dll_x86.exists()
        && fs::read_to_string(&version_file)
            .map(|v| v.trim() == latest_tag)
            .unwrap_or(false);

    if already_current {
        return Ok(dir);
    }

    let asset_url = resp
        .get("assets")
        .and_then(|a| a.as_array())
        .and_then(|arr| {
            arr.iter().find(|a| {
                a.get("name").and_then(|n| n.as_str()) == Some(GBE_ASSET_NAME)
            })
        })
        .and_then(|a| a.get("browser_download_url"))
        .and_then(|u| u.as_str())
        .ok_or_else(|| anyhow!("asset '{}' not found in latest gbe_fork release", GBE_ASSET_NAME))?
        .to_string();

    let sp = spinner();
    sp.set_message(format!("Downloading gbe_fork {} ({})...", latest_tag, GBE_ASSET_NAME));
    let bytes = client
        .get(&asset_url)
        .send()
        .await
        .context("downloading gbe_fork release asset")?
        .bytes()
        .await
        .context("reading gbe_fork release asset body")?;
    sp.finish_and_clear();

    if dir.exists() {
        let _ = fs::remove_dir_all(&dir);
    }

    let tmp_7z = std::env::temp_dir().join("gsesg_v3_gbe_release.7z");
    fs::write(&tmp_7z, &bytes).context("writing temp 7z file")?;
    sevenz_rust2::decompress_file(&tmp_7z, exe_dir())
        .map_err(|e| anyhow!("extracting gbe_fork release 7z: {}", e))?;
    let _ = fs::remove_file(&tmp_7z);

    fs::write(&version_file, &latest_tag).context("writing .version marker")?;

    Ok(dir)
}

fn copy_gbe_dlls(gbe_dir: Option<&PathBuf>, out_dir: &Path, arch: &DllArch, experimental: bool) {
    let Some(gbe_dir) = gbe_dir else { return };
    let variant = if experimental { "experimental" } else { "regular" };
    let dll_x64 = gbe_dir.join(variant).join("x64").join("steam_api64.dll");
    let dll_x86 = gbe_dir.join(variant).join("x86").join("steam_api.dll");
    let want_x64 = !matches!(arch, DllArch::X86Only);
    let want_x86 = !matches!(arch, DllArch::X64Only);

    let mut copied = Vec::new();
    if want_x64 && dll_x64.exists() {
        if fs::copy(&dll_x64, out_dir.join("steam_api64.dll")).is_ok() {
            copied.push("steam_api64.dll");
        }
    }
    if want_x86 && dll_x86.exists() {
        if fs::copy(&dll_x86, out_dir.join("steam_api.dll")).is_ok() {
            copied.push("steam_api.dll");
        }
    }
    if !copied.is_empty() {
        let suffix = match arch {
            DllArch::X64Only => " — detected 64-bit-only via appinfo",
            DllArch::X86Only => " — detected 32-bit-only via appinfo",
            DllArch::Both => "",
        };
        ok(&format!("{}                (from release/{}{})", copied.join(" + "), variant, suffix));
    } else {
        warn(&format!("steam_api64.dll / steam_api.dll — release/{} not found, skipped", variant));
    }
}

enum DllArch {
    X64Only,
    X86Only,
    Both,
}

async fn detect_dll_arch(client: &Client, app_id: u64) -> DllArch {
    match detect_dll_arch_inner(client, app_id).await {
        Ok(arch) => arch,
        Err(_) => DllArch::Both,
    }
}

fn path_arch_hint(exe: &str) -> Option<&'static str> {
    let lower = exe.to_lowercase();
    let is_64 = lower.contains("x64") || lower.contains("win64") || lower.contains("_64\\")
        || lower.contains("_64/") || lower.contains("64-bit");
    let is_32 = lower.contains("x86") || lower.contains("win32") || lower.contains("32-bit");
    match (is_64, is_32) {
        (true, false) => Some("64"),
        (false, true) => Some("32"),
        _ => None,
    }
}

async fn detect_dll_arch_inner(client: &Client, app_id: u64) -> Result<DllArch> {
    let info_url = format!("https://api.steamcmd.net/v1/info/{}", app_id);
    let resp: Value = client.get(&info_url).send().await?.json().await?;

    let app_key = app_id.to_string();
    let launch = resp
        .get("data")
        .and_then(|d| d.get(&app_key))
        .and_then(|a| a.get("config"))
        .and_then(|c| c.get("launch"))
        .and_then(|l| l.as_object())
        .ok_or_else(|| anyhow!("no launch entries in steamcmd.net response"))?;

    let mut seen_64 = false;
    let mut seen_32 = false;

    for entry in launch.values() {
        let oslist = entry
            .get("config")
            .and_then(|c| c.get("oslist"))
            .and_then(|o| o.as_str());
        if let Some(list) = oslist {
            if !list.split(',').any(|p| p.trim().eq_ignore_ascii_case("windows")) {
                continue;
            }
        }
        let exe = entry.get("executable").and_then(|e| e.as_str()).unwrap_or("");
        if !exe.to_lowercase().ends_with(".exe") {
            continue;
        }

        let arch = entry
            .get("config")
            .and_then(|c| c.get("osarch"))
            .and_then(|a| a.as_str())
            .map(|s| s.to_string())
            .or_else(|| path_arch_hint(exe).map(|s| s.to_string()));

        match arch.as_deref() {
            Some("64") => seen_64 = true,
            Some("32") => seen_32 = true,
            _ => {}
        }
    }

    match (seen_64, seen_32) {
        (true, false) => Ok(DllArch::X64Only),
        (false, true) => Ok(DllArch::X86Only),
        (true, true) => Ok(DllArch::Both),
        (false, false) => Err(anyhow!("no architecture signal found")),
    }
}

#[derive(Deserialize, Debug, Clone)]
struct Achievement {
    name: String,
    #[serde(rename = "displayName")]
    display_name: String,
    description: Option<String>,
    hidden: Option<u8>,
    icon: Option<String>,
    icongray: Option<String>,
}

#[derive(Serialize, Debug)]
struct GbeAchievement {
    description: BTreeMap<String, String>,
    #[serde(rename = "displayName")]
    display_name: BTreeMap<String, String>,
    hidden: u8,
    icon: String,
    #[serde(rename = "icon_gray")]
    icon_gray: String,
    name: String,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
struct GbeStat {
    name: String,
    #[serde(rename = "type")]
    stat_type: String,
    default: String,
    #[serde(default = "default_stat_global")]
    global: String,
}

fn default_stat_global() -> String {
    "0".to_string()
}

fn parse_stats(schema: &Value) -> Vec<GbeStat> {
    schema
        .get("game")
        .and_then(|g| g.get("availableGameStats"))
        .and_then(|s| s.get("stats"))
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| {
                    let name = v.get("name")?.as_str()?.to_string();
                    let raw_type = v.get("displayType").and_then(|t| t.as_str()).unwrap_or("int");
                    let stat_type = if raw_type.eq_ignore_ascii_case("float") {
                        "float"
                    } else {
                        "int"
                    };
                    let default_val = v
                        .get("defaultvalue")
                        .map(|d| {
                            if stat_type == "float" {
                                format!("{:.1}", d.as_f64().unwrap_or(0.0))
                            } else {
                                format!("{}", d.as_i64().unwrap_or(0))
                            }
                        })
                        .unwrap_or_else(|| if stat_type == "float" { "0.0".into() } else { "0".into() });
                    let global = if stat_type == "float" { "0.0".to_string() } else { "0".to_string() };
                    Some(GbeStat {
                        name,
                        stat_type: stat_type.to_string(),
                        default: default_val,
                        global,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

async fn steam_search(client: &Client, query: &str) -> Result<Vec<(u64, String)>> {
    let url = format!(
        "https://store.steampowered.com/api/storesearch/?term={}&cc=us&l=english",
        urlencoding::encode(query)
    );
    let resp: Value = client.get(&url).send().await?.json().await?;
    let items = resp
        .get("items")
        .and_then(|v| v.as_array())
        .context("No items in search result")?;
    Ok(items
        .iter()
        .filter_map(|v| {
            let id = v.get("id")?.as_u64()?;
            let name = v.get("name")?.as_str()?.to_string();
            Some((id, name))
        })
        .collect())
}

async fn fetch_app_details(client: &Client, app_id: u64) -> Result<Value> {
    let url = format!(
        "https://store.steampowered.com/api/appdetails/?appids={}&cc=us&l=english",
        app_id
    );
    let resp: Value = client.get(&url).send().await?.json().await?;
    let entry = resp
        .get(&app_id.to_string())
        .context("App ID missing from response")?;
    if !entry
        .get("success")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        return Err(anyhow!("Steam returned success=false for App ID {}", app_id));
    }
    entry.get("data").cloned().context("No 'data' in response")
}

/// Fetches the complete DLC id list from Steam's internal appinfo (via the
/// free api.steamcmd.net mirror), which includes bonus/bundle items that
/// the public store appdetails "dlc" field often omits.
async fn fetch_full_dlc_ids(client: &Client, app_id: u64) -> Vec<u64> {
    let url = format!("https://api.steamcmd.net/v1/info/{}", app_id);
    let resp: Value = match client.get(&url).send().await {
        Ok(r) => match r.json().await {
            Ok(j) => j,
            Err(_) => return Vec::new(),
        },
        Err(_) => return Vec::new(),
    };
    resp.get("data")
        .and_then(|d| d.get(app_id.to_string()))
        .and_then(|a| a.get("extended"))
        .and_then(|e| e.get("listofdlc"))
        .and_then(|l| l.as_str())
        .map(|s| s.split(',').filter_map(|p| p.trim().parse::<u64>().ok()).collect())
        .unwrap_or_default()
}

async fn fetch_dlc_name(client: &Client, dlc_id: u64) -> String {
    let url = format!(
        "https://store.steampowered.com/api/appdetails/?appids={}&filters=basic&cc=us&l=english",
        dlc_id
    );
    let store_name = async {
        let resp = client.get(&url).send().await.ok()?;
        let json: Value = resp.json().await.ok()?;
        json.get(&dlc_id.to_string())
            .and_then(|v| v.get("data"))
            .and_then(|d| d.get("name"))
            .and_then(|n| n.as_str())
            .map(|s| s.to_string())
    }
    .await;
    if let Some(name) = store_name {
        return name;
    }

    // Store appdetails fails for bonus/bundle-only items that never had a
    // standalone storefront page — fall back to the internal appinfo name.
    let cmd_url = format!("https://api.steamcmd.net/v1/info/{}", dlc_id);
    if let Ok(resp) = client.get(&cmd_url).send().await {
        if let Ok(json) = resp.json::<Value>().await {
            if let Some(name) = json
                .get("data")
                .and_then(|d| d.get(dlc_id.to_string()))
                .and_then(|a| a.get("common"))
                .and_then(|c| c.get("name"))
                .and_then(|n| n.as_str())
            {
                return name.to_string();
            }
        }
    }

    format!("DLC {}", dlc_id)
}

async fn fetch_schema(client: &Client, app_id: u64, api_key: &str, lang: &str) -> Result<Value> {
    let url = format!(
        "https://api.steampowered.com/ISteamUserStats/GetSchemaForGame/v2/?key={}&appid={}&l={}",
        api_key, app_id, lang
    );
    let resp: Value = client.get(&url).send().await?.json().await?;
    Ok(resp)
}

/// GBE's achievements.json uses Steam's standard API language codes as
/// displayName/description keys, except Spanish-Latin America which is
/// spelled "LATAM" (uppercase) instead of the usual "latam".
fn achievement_lang_key(api_code: &str) -> String {
    if api_code == "latam" {
        "LATAM".to_string()
    } else {
        api_code.to_string()
    }
}

fn parse_achievements(schema: &Value) -> Vec<Achievement> {
    schema
        .get("game")
        .and_then(|g| g.get("availableGameStats"))
        .and_then(|s| s.get("achievements"))
        .and_then(|a| a.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| serde_json::from_value::<Achievement>(v.clone()).ok())
                .collect()
        })
        .unwrap_or_default()
}

async fn fetch_branches(client: &Client, app_id: u64) -> Value {
    let default = || json!({ "public": { "BuildID": "0", "TimeUpdated": "0" } });

    // The public ISteamApps/GetAppBranches Web API endpoint no longer exists
    // (verified live — "Method 'GetAppBranches' not found"). Steam's internal
    // appinfo via the free api.steamcmd.net mirror still has the full branch
    // list (same source already used for depots/DLC).
    let url = format!("https://api.steamcmd.net/v1/info/{}", app_id);
    let resp: Value = match client.get(&url).send().await {
        Ok(r) => match r.json().await {
            Ok(j) => j,
            Err(_) => return default(),
        },
        Err(_) => return default(),
    };
    let branches = match resp
        .get("data")
        .and_then(|d| d.get(app_id.to_string()))
        .and_then(|a| a.get("depots"))
        .and_then(|d| d.get("branches"))
        .and_then(|b| b.as_object())
    {
        Some(b) => b,
        None => return default(),
    };

    fn as_string(v: &Value) -> Option<String> {
        v.as_str()
            .map(|s| s.to_string())
            .or_else(|| v.as_u64().map(|n| n.to_string()))
    }

    let mut obj = serde_json::Map::new();
    for (name, b) in branches {
        let mut entry = serde_json::Map::new();
        if let Some(bid) = b.get("buildid").and_then(as_string) {
            entry.insert("BuildID".into(), json!(bid));
        }
        if let Some(tu) = b.get("timeupdated").and_then(as_string) {
            entry.insert("TimeUpdated".into(), json!(tu));
        }
        if let Some(pwd) = b.get("pwdrequired").and_then(as_string) {
            if let Ok(n) = pwd.parse::<u64>() {
                entry.insert("PasswordRequired".into(), json!(n));
            }
        }
        if !entry.is_empty() {
            obj.insert(name.clone(), Value::Object(entry));
        }
    }
    if obj.is_empty() {
        default()
    } else {
        Value::Object(obj)
    }
}

/// Fetches the app's depot IDs from Steam's internal appinfo (via the free
/// api.steamcmd.net mirror). The public store packagedetails API no longer
/// reliably returns a "depot_ids" field, so this is the only dependable
/// source left for `depots.txt`.
async fn fetch_depots(client: &Client, app_id: u64) -> Vec<u64> {
    let url = format!("https://api.steamcmd.net/v1/info/{}", app_id);
    let resp: Value = match client.get(&url).send().await {
        Ok(r) => match r.json().await {
            Ok(j) => j,
            Err(_) => return Vec::new(),
        },
        Err(_) => return Vec::new(),
    };
    let depots_obj = match resp
        .get("data")
        .and_then(|d| d.get(app_id.to_string()))
        .and_then(|a| a.get("depots"))
        .and_then(|d| d.as_object())
    {
        Some(o) => o,
        None => return Vec::new(),
    };

    let mut depots: BTreeSet<u64> = BTreeSet::new();
    for key in depots_obj.keys() {
        // The "depots" object also contains non-numeric metadata keys
        // (branches, baselanguages, overridescddb, ...) — skip those.
        if let Ok(id) = key.parse::<u64>() {
            depots.insert(id);
        }
    }
    depots.into_iter().collect()
}

async fn download(client: &Client, url: &str) -> Result<Vec<u8>> {
    let bytes = client.get(url).send().await?.bytes().await?;
    Ok(bytes.to_vec())
}

fn map_language(raw: &str) -> Option<&'static str> {
    match raw.trim().to_lowercase().as_str() {
        "english" => Some("english"),
        "french" => Some("french"),
        "italian" => Some("italian"),
        "german" => Some("german"),
        "spanish - spain" | "spanish" => Some("spanish"),
        "spanish - latin america" => Some("latam"),
        "czech" => Some("czech"),
        "danish" => Some("danish"),
        "dutch" => Some("dutch"),
        "finnish" => Some("finnish"),
        "greek" => Some("greek"),
        "hungarian" => Some("hungarian"),
        "indonesian" => Some("indonesian"),
        "japanese" => Some("japanese"),
        "korean" => Some("koreana"),
        "norwegian" => Some("norwegian"),
        "polish" => Some("polish"),
        "portuguese - portugal" | "portuguese" => Some("portuguese"),
        "portuguese - brazil" => Some("brazilian"),
        "romanian" => Some("romanian"),
        "russian" => Some("russian"),
        "simplified chinese" => Some("schinese"),
        "traditional chinese" => Some("tchinese"),
        "swedish" => Some("swedish"),
        "thai" => Some("thai"),
        "turkish" => Some("turkish"),
        "ukrainian" => Some("ukrainian"),
        "vietnamese" => Some("vietnamese"),
        "arabic" => Some("arabic"),
        "bulgarian" => Some("bulgarian"),
        _ => None,
    }
}

fn parse_languages(raw: &str) -> Vec<&'static str> {
    let no_html = Regex::new(r"<[^>]+>").unwrap().replace_all(raw, "");
    let clean = no_html
        .replace("languages with full audio support", "")
        .replace('*', "")
        .replace("  ", " ");
    let mut langs = Vec::new();
    for part in clean.split(',') {
        if let Some(m) = map_language(part.trim()) {
            if !langs.contains(&m) {
                langs.push(m);
            }
        }
    }
    langs
}

fn extract_interfaces(dll_path: &Path) -> Result<Vec<String>> {
    let bytes = fs::read(dll_path)?;
    let pat = concat!(
        r"(?:SteamClient|SteamGameServerStats|SteamGameServer|SteamMatchMakingServers",
        r"|SteamMatchMaking|SteamUser|SteamFriends|SteamUtils|SteamNetworking",
        r"|STEAMUSERSTATS_INTERFACE_VERSION|STEAMAPPS_INTERFACE_VERSION",
        r"|STEAMREMOTESTORAGE_INTERFACE_VERSION|STEAMSCREENSHOTS_INTERFACE_VERSION",
        r"|STEAMHTTP_INTERFACE_VERSION|STEAMUNIFIEDMESSAGES_INTERFACE_VERSION",
        r"|STEAMCONTROLLER_INTERFACE_VERSION|SteamController",
        r"|STEAMUGC_INTERFACE_VERSION|STEAMAPPLIST_INTERFACE_VERSION",
        r"|STEAMMUSIC_INTERFACE_VERSION|STEAMMUSICREMOTE_INTERFACE_VERSION",
        r"|STEAMHTMLSURFACE_INTERFACE_VERSION_|STEAMINVENTORY_INTERFACE_V",
        r"|STEAMVIDEO_INTERFACE_V|SteamMasterServerUpdater)\d{3}",
    );
    let pattern = Regex::new(pat)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut found: BTreeSet<String> = BTreeSet::new();
    for m in pattern.find_iter(&text) {
        found.insert(m.as_str().to_string());
    }
    Ok(found.into_iter().collect())
}

fn spinner() -> ProgressBar {
    let pb = ProgressBar::new_spinner();
    pb.set_style(
        ProgressStyle::default_spinner()
            .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"])
            .template("{spinner:.cyan} {msg}")
            .unwrap(),
    );
    pb.enable_steady_tick(Duration::from_millis(80));
    pb
}

fn bar(len: u64, mp: &MultiProgress) -> ProgressBar {
    let pb = mp.add(ProgressBar::new(len));
    pb.set_style(
        ProgressStyle::default_bar()
            .template("    {bar:42.cyan/blue} {pos:>3}/{len:3}  {msg:.dim}")
            .unwrap()
            .progress_chars("█▓░"),
    );
    pb
}

fn ok(msg: &str) {
    println!("  {} {}", "+".green().bold(), msg);
}

fn info(msg: &str) {
    println!("  {} {}", "→".cyan(), msg);
}

fn warn(msg: &str) {
    println!("  {} {}", "!".yellow(), msg);
}

#[tokio::main]
async fn main() -> Result<()> {
    #[cfg(windows)]
    let _ = colored::control::set_virtual_terminal(true);

    let args = Cli::parse();

    println!();
    println!("{}", "  ╔══════════════════════════════════╗".bright_blue());
    println!("{}", "  ║   GSE Settings Generator v3.0.0  ║".bright_blue().bold());
    println!("{}", "  ╚══════════════════════════════════╝".bright_blue());
    println!();

    let (tpl, just_seeded) = load_templates();
    if just_seeded {
        println!(
            "  {} created {} next to the exe with the default .ini/font/sound files.",
            "+".green(),
            "templates/".bold()
        );
        println!("    Edit those files BEFORE generating to change defaults for every future run.");
        println!();
    }

    let client = Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                     (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36")
        .timeout(Duration::from_secs(30))
        .build()?;

    let gbe_dir = match ensure_gbe_release(&client).await {
        Ok(dir) => Some(dir),
        Err(e) => {
            warn(&format!("gbe_fork release (steam_api DLLs) unavailable — {}", e));
            None
        }
    };

    let (app_id, game_name) = if let Ok(id) = args.query.trim().parse::<u64>() {
        let sp = spinner();
        sp.set_message(format!("Fetching details for App ID {}...", id));
        let data = fetch_app_details(&client, id).await?;
        let name = data
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown")
            .to_string();
        sp.finish_and_clear();
        ok(&format!(
            "Found  {} {}",
            name.yellow().bold(),
            format!("({})", id).dimmed()
        ));
        (id, name)
    } else {
        let sp = spinner();
        sp.set_message(format!("Searching for \"{}\"...", args.query));
        let results = steam_search(&client, &args.query).await?;
        sp.finish_and_clear();
        if results.is_empty() {
            return Err(anyhow!("No games found for \"{}\"", args.query));

        }
        if results.len() > 1 {
            println!("  {} Multiple matches — using top result:", "→".cyan());
            for (i, (id, name)) in results.iter().take(5).enumerate() {
                println!(
                    "      {}  {} {}",
                    format!("[{}]", i + 1).dimmed(),
                    name,
                    format!("({})", id).dimmed()
                );
            }
            println!();
        }
        let (id, name) = results.into_iter().next().unwrap();
        ok(&format!(
            "Found  {} {}",
            name.yellow().bold(),
            format!("({})", id).dimmed()
        ));
        (id, name)
    };

    let sp = spinner();
    sp.set_message("Fetching full app data...");
    let app_data = fetch_app_details(&client, app_id).await?;
    sp.finish_and_clear();

    let safe_name: String = game_name
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();

    let out_dir = args
        .output
        .clone()
        .unwrap_or_else(|| PathBuf::from(format!("{} ({})", safe_name, app_id)));
    let settings = out_dir.join("steam_settings");
    let ach_images = settings.join("achievement_images");
    let fonts_dir = settings.join("fonts");
    let sounds_dir = settings.join("sounds");

    fs::create_dir_all(&settings)?;
    fs::create_dir_all(&ach_images)?;
    fs::create_dir_all(&fonts_dir)?;
    fs::create_dir_all(&sounds_dir)?;
    ok(&format!("Output  {}", out_dir.display().to_string().cyan()));
    println!();

    fs::write(settings.join("steam_appid.txt"), format!("{}\n", app_id))?;
    ok("steam_appid.txt");

    let raw_langs = app_data
        .get("supported_languages")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let langs = parse_languages(raw_langs);
    fs::write(
        settings.join("supported_languages.txt"),
        langs.join("\n") + "\n",
    )?;
    ok(&format!(
        "supported_languages.txt  ({} languages)",
        langs.len()
    ));

    let mut dlc_ids: Vec<u64> = app_data
        .get("dlc")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_u64()).collect())
        .unwrap_or_default();

    // The public store "dlc" field often misses bonus/bundle-only items —
    // merge in the complete list from Steam's internal appinfo.
    for id in fetch_full_dlc_ids(&client, app_id).await {
        if !dlc_ids.contains(&id) {
            dlc_ids.push(id);
        }
    }

    info(&format!("Fetching {} DLC name(s)...", dlc_ids.len()));

    let mp = MultiProgress::new();
    let mut dlc_entries: Vec<(u64, String)> = Vec::new();

    if !dlc_ids.is_empty() {
        let pb = bar(dlc_ids.len() as u64, &mp);
        for chunk in dlc_ids.chunks(5) {
            let tasks: Vec<_> = chunk
                .iter()
                .map(|&id| {
                    let c = client.clone();
                    async move { (id, fetch_dlc_name(&c, id).await) }
                })
                .collect();
            let results = futures::future::join_all(tasks).await;
            for (id, name) in results {
                pb.set_message(name.clone());
                dlc_entries.push((id, name));
                pb.inc(1);
            }
        }
        pb.finish_and_clear();
    }

    let mut dlc_lines = String::new();
    for (id, name) in &dlc_entries {
        dlc_lines.push_str(&format!("{}={}\r\n", id, name));
    }
    let unlock_re = Regex::new(r"(?m)^unlock_all=(\d+)\r?\n").unwrap();
    let app_ini = if let Some(caps) = unlock_re.captures(&tpl.app_ini) {
        let current_val = &caps[1];
        let final_val = if args.unlock_all_dlc { "1" } else { current_val };
        let whole_match = caps.get(0).unwrap().as_str();
        tpl.app_ini.replacen(
            whole_match,
            &format!("unlock_all={}\r\n{}", final_val, dlc_lines),
            1,
        )
    } else {
        let final_val = if args.unlock_all_dlc { "1" } else { "0" };
        format!(
            "{}\r\n[app::dlcs]\r\nunlock_all={}\r\n{}",
            tpl.app_ini.trim_end(),
            final_val,
            dlc_lines
        )
    };
    fs::write(settings.join("configs.app.ini"), &app_ini)?;
    ok(&format!(
        "configs.app.ini          ({} DLCs)",
        dlc_entries.len()
    ));

    let mut user_ini = tpl.user_ini.clone();
    if let Some(username) = &args.username {
        user_ini = user_ini.replacen("account_name=gse_user", &format!("account_name={}", username), 1);
    }
    if let Some(steamid) = &args.steamid {
        user_ini = user_ini.replacen(
            "account_steamid=76561197960287930",
            &format!("account_steamid={}", steamid),
            1,
        );
    }
    if let Some(language) = &args.language {
        user_ini = user_ini.replacen("language=english", &format!("language={}", language), 1);
    }
    if let Some(ip_country) = &args.ip_country {
        user_ini = user_ini.replacen("ip_country=US", &format!("ip_country={}", ip_country), 1);
    }
    fs::write(settings.join("configs.user.ini"), &user_ini)?;
    let shown_name = user_ini
        .lines()
        .find_map(|l| l.strip_prefix("account_name="))
        .unwrap_or("?");
    let shown_lang = user_ini
        .lines()
        .find_map(|l| l.strip_prefix("language="))
        .unwrap_or("?");
    ok(&format!(
        "configs.user.ini         (name={}, lang={})",
        shown_name, shown_lang
    ));

    fs::write(settings.join("configs.main.ini"), &tpl.main_ini)?;
    ok("configs.main.ini");

    fs::write(settings.join("configs.overlay.ini"), &tpl.overlay_ini)?;
    ok("configs.overlay.ini");

    fs::write(fonts_dir.join("Roboto-Medium.ttf"), &tpl.font)?;
    fs::write(
        sounds_dir.join("overlay_achievement_notification.wav"),
        &tpl.sound_ach,
    )?;
    fs::write(
        sounds_dir.join("overlay_friend_notification.wav"),
        &tpl.sound_friend,
    )?;
    ok("fonts/ + sounds/             (overlay assets)");

    fs::write(settings.join("emu_version.txt"), EMU_VERSION_TXT)?;
    ok("emu_version.txt");

    let sp = spinner();
    sp.set_message("Fetching branch info...");
    let branches = fetch_branches(&client, app_id).await;
    sp.finish_and_clear();
    fs::write(
        settings.join("branches.json"),
        serde_json::to_string_pretty(&branches)?,
    )?;
    ok(&format!(
        "branches.json            ({} branch(es))",
        branches.as_object().map(|o| o.len()).unwrap_or(0)
    ));

    let sp = spinner();
    sp.set_message("Fetching depot IDs...");
    let depots = fetch_depots(&client, app_id).await;
    sp.finish_and_clear();

    if depots.is_empty() {
        warn("depots.txt — no depots found (skipped)");
    } else {
        let depot_str: String = depots
            .iter()
            .map(|d| d.to_string())
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        fs::write(settings.join("depots.txt"), &depot_str)?;
        ok(&format!(
            "depots.txt               ({} depots)",
            depots.len()
        ));
    }

    if !args.no_achievements {
        let sp = spinner();
        sp.set_message("Fetching achievements schema...");
        let schema_result = fetch_schema(&client, app_id, &args.api_key, "english").await;
        sp.finish_and_clear();

        match schema_result {
            Ok(schema) => {
                let achievements = parse_achievements(&schema);
                let stats = parse_stats(&schema);

                if !stats.is_empty() {
                    fs::write(settings.join("stats.json"), serde_json::to_string_pretty(&stats)?)?;
                    ok(&format!("stats.json               ({} stats)", stats.len()));
                }

                if !achievements.is_empty() {
                    let total = achievements.len();

                    // English text is always collected above. Now fetch the
                    // same schema again for every other language the store
                    // page lists as supported, so displayName/description
                    // carry every translation GBE understands instead of
                    // only English.
                    let mut display_map: HashMap<String, BTreeMap<String, String>> = HashMap::new();
                    let mut desc_map: HashMap<String, BTreeMap<String, String>> = HashMap::new();
                    for ach in &achievements {
                        display_map
                            .entry(ach.name.clone())
                            .or_default()
                            .insert("english".to_string(), ach.display_name.clone());
                        if let Some(d) = &ach.description {
                            desc_map
                                .entry(ach.name.clone())
                                .or_default()
                                .insert("english".to_string(), d.clone());
                        }
                    }

                    let extra_langs: Vec<&str> = langs.iter().copied().filter(|l| *l != "english").collect();
                    if !extra_langs.is_empty() {
                        let lp = bar(extra_langs.len() as u64, &mp);
                        lp.set_message("fetching translations...");
                        for chunk in extra_langs.chunks(5) {
                            let tasks: Vec<_> = chunk
                                .iter()
                                .map(|&lang| {
                                    let c = client.clone();
                                    let key = args.api_key.clone();
                                    async move { (lang, fetch_schema(&c, app_id, &key, lang).await) }
                                })
                                .collect();
                            let results = futures::future::join_all(tasks).await;
                            for (lang, res) in results {
                                if let Ok(schema_l) = res {
                                    let json_key = achievement_lang_key(lang);
                                    for ach in parse_achievements(&schema_l) {
                                        display_map
                                            .entry(ach.name.clone())
                                            .or_default()
                                            .insert(json_key.clone(), ach.display_name.clone());
                                        if let Some(d) = &ach.description {
                                            desc_map
                                                .entry(ach.name.clone())
                                                .or_default()
                                                .insert(json_key.clone(), d.clone());
                                        }
                                    }
                                }
                                lp.inc(1);
                            }
                        }
                        lp.finish_and_clear();
                    }

                    let pb = bar(total as u64, &mp);
                    pb.set_message("downloading...");

                    let mut gbe_achs: Vec<GbeAchievement> = Vec::new();

                    for ach in &achievements {
                        let icon_file = ach
                            .icon
                            .as_deref()
                            .and_then(|u| u.rsplit('/').next())
                            .unwrap_or("unknown.jpg")
                            .to_string();
                        let icongray_file = ach
                            .icongray
                            .as_deref()
                            .and_then(|u| u.rsplit('/').next())
                            .unwrap_or("unknown_gray.jpg")
                            .to_string();

                        if !args.no_images {
                            if let Some(url) = &ach.icon {
                                let dest = ach_images.join(&icon_file);
                                if !dest.exists() {
                                    if let Ok(bytes) = download(&client, url).await {
                                        let _ = fs::write(&dest, &bytes);
                                    }
                                }
                            }
                            if let Some(url) = &ach.icongray {
                                let dest = ach_images.join(&icongray_file);
                                if !dest.exists() {
                                    if let Ok(bytes) = download(&client, url).await {
                                        let _ = fs::write(&dest, &bytes);
                                    }
                                }
                            }
                        }

                        gbe_achs.push(GbeAchievement {
                            description: desc_map.get(&ach.name).cloned().unwrap_or_default(),
                            display_name: display_map.get(&ach.name).cloned().unwrap_or_default(),
                            hidden: ach.hidden.unwrap_or(0),
                            icon: format!("achievement_images/{}", icon_file),
                            icon_gray: format!("achievement_images/{}", icongray_file),
                            name: ach.name.clone(),
                        });

                        pb.set_message(ach.display_name.chars().take(40).collect::<String>());
                        pb.inc(1);
                    }

                    pb.finish_and_clear();
                    fs::write(
                        settings.join("achievements.json"),
                        serde_json::to_string_pretty(&gbe_achs)?,
                    )?;
                    ok(&format!(
                        "achievements.json        ({} achievements, {} language(s){})",
                        total,
                        extra_langs.len() + 1,
                        if args.no_images { "" } else { " + images" }
                    ));
                } else {
                    warn("achievements.json — no achievements for this game");
                }
            }
            Err(e) => warn(&format!("achievements.json — {}", e)),
        }
    }

    if let Some(dll) = &args.steam_api {
        info(&format!(
            "Extracting interfaces from {}...",
            dll.display()
        ));
        match extract_interfaces(dll) {
            Ok(ifaces) if !ifaces.is_empty() => {
                fs::write(
                    settings.join("steam_interfaces.txt"),
                    ifaces.join("\n") + "\n",
                )?;
                ok(&format!(
                    "steam_interfaces.txt     ({} interfaces)",
                    ifaces.len()
                ));
            }
            Ok(_) => warn("steam_interfaces.txt — no interfaces found in DLL"),
            Err(e) => warn(&format!("steam_interfaces.txt — {}", e)),
        }
    }

    let dll_arch = detect_dll_arch(&client, app_id).await;
    copy_gbe_dlls(gbe_dir.as_ref(), &out_dir, &dll_arch, args.experimental);

    println!();
    println!(
        "{}",
        "  ╔══════════════════════════════════════════════╗".green()
    );
    println!(
        "  {}  {}  {}",
        "║".green(),
        format!(
            "Done!  {}  ({})",
            game_name.yellow().bold(),
            app_id.to_string().dimmed()
        ),
        "║".green()
    );
    println!(
        "{}",
        "  ╚══════════════════════════════════════════════╝".green()
    );
    println!("  {}", out_dir.display().to_string().cyan());
    println!();

    Ok(())
}
