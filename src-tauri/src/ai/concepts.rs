use crate::db::normalize_tag_name;
use anyhow::Result;
use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const CACHE_MAGIC: &[u8; 8] = b"TGCONC01";

#[derive(Debug, Clone)]
pub struct ConceptSpec {
    pub tag: String,
    pub category: String,
    pub prompt: String,
    pub is_custom: bool,
    pub min_ocr_chars: usize,
}

#[derive(Debug, Clone)]
pub struct CompiledConcept {
    pub tag: String,
    pub category: String,
    pub is_custom: bool,
    pub min_ocr_chars: usize,
    pub embedding: Vec<f32>,
}

pub fn count_ocr_alnum_chars(text: &str) -> usize {
    text.chars().filter(|c| c.is_alphanumeric()).count()
}

/// Minimum alphanumeric OCR characters required when PP-OCRv6s has inspected the image.
/// Prevents textless artworks (e.g. an anime close-up) or single-word watermarks from ever
/// receiving text/UI screenshot tags like `4chan_screenshot` or `discord_screenshot`.
pub fn min_ocr_chars_for_tag(tag: &str) -> usize {
    match tag {
        // Text-heavy platform threads, chat UIs, terminals, code & documents
        "4chan_screenshot"
        | "greentext"
        | "discord_screenshot"
        | "twitter_screenshot"
        | "reddit_screenshot"
        | "chat_log"
        | "code_editor"
        | "terminal_console"
        | "blue_screen_of_death"
        | "spreadsheet"
        | "infographic"
        | "document_page"
        | "receipt_invoice"
        | "iceberg_chart"
        | "starter_pack_meme" => 12,

        // Short-caption memes & social/video UI overlays
        "caption_meme"
        | "impact_font_meme"
        | "demotivational_poster"
        | "tier_list"
        | "alignment_chart"
        | "political_compass_meme"
        | "change_my_mind_meme"
        | "youtube_screenshot"
        | "tiktok_screenshot"
        | "instagram_screenshot"
        | "twitch_stream"
        | "error_dialog"
        | "chart_graph"
        | "news_headline" => 6,

        _ => 0,
    }
}

pub fn prune_text_gated_siglip_tags_for_image(
    conn: &rusqlite::Connection,
    image_id: i64,
    ocr_alnum_chars: usize,
) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare(
        "SELECT it.tag_id, t.name
         FROM image_tags it
         JOIN tags t ON t.id = it.tag_id
         WHERE it.image_id = ?1
           AND it.source = 'siglip2'
           AND it.status NOT IN ('confirmed', 'dismissed')",
    )?;
    let to_remove: Vec<i64> = stmt
        .query_map(rusqlite::params![image_id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?
        .flatten()
        .filter_map(|(tid, tname)| {
            let req = min_ocr_chars_for_tag(&tname);
            if req > 0 && ocr_alnum_chars < req {
                Some(tid)
            } else {
                None
            }
        })
        .collect();

    let mut deleted = 0usize;
    for tid in to_remove {
        deleted += conn.execute(
            "DELETE FROM image_tags WHERE image_id = ?1 AND tag_id = ?2",
            rusqlite::params![image_id, tid],
        )?;
    }
    Ok(deleted)
}

/// Curated high-signal concepts where Danbooru/CAFormer is blind:
/// Internet memes, reaction templates, platform screenshots, gaming/pop-culture franchises,
/// animals, everyday photography, tech/vehicles, and historical/public figures.
const BUILTIN_CONCEPTS: &[(&str, &str, &str)] = &[
    // --- 1. Internet Memes & Reaction Archetypes ---
    ("meme", "general", "internet meme image with funny caption text"),
    ("shitpost", "general", "absurd ironic internet shitpost meme"),
    ("reaction_image", "general", "funny expressive reaction face image"),
    ("caption_meme", "general", "meme with bold white top text caption bar"),
    ("impact_font_meme", "general", "classic meme with white impact font top and bottom text"),
    ("demotivational_poster", "general", "black border demotivational poster meme with title text"),
    ("deep_fried_meme", "general", "heavily oversaturated distorted deep fried internet meme"),
    ("rage_comic", "general", "classic ms paint drawn rage comic meme panel"),
    ("greentext", "general", "4chan anonymous imageboard post with green >text story"),
    ("starter_pack_meme", "general", "collage starter pack meme with multiple items on white background"),
    ("tier_list", "general", "s a b c d f ranking tier list chart rows"),
    ("alignment_chart", "general", "3x3 grid alignment chart meme"),
    ("iceberg_chart", "general", "iceberg tiers conspiracy lore chart meme"),
    ("political_compass_meme", "general", "four quadrant red blue green yellow political compass meme"),
    ("virgin_vs_chad", "general", "virgin walk versus stride chad comparison meme illustration"),
    ("pepe_the_frog", "character", "pepe the green cartoon frog meme character"),
    ("apu_apustaja", "character", "crudely drawn cute little frog helper apu apustaja"),
    ("wojak", "character", "bald white lineart feels guy wojak meme character"),
    ("soyjak", "character", "pointing open mouth glasses stubble soyjak meme face"),
    ("doomer", "character", "doomer wearing black beanie smoking cigarette at night meme"),
    ("chad_yes", "character", "nordic bearded blonde profile yes chad meme"),
    ("gigachad", "character", "muscular monochrome jawline gigachad bodybuilder photo meme"),
    ("doge", "character", "famous side eye shiba inu doge meme dog"),
    ("cheems", "character", "sitting yellow shiba inu dog cheems bonk meme"),
    ("trollface", "character", "black and white grinning mischievous trollface meme drawing"),
    ("gondola_meme", "character", "silent armless brown walking creature gondola meme"),
    ("spurdo_sparde", "character", "crudely drawn beige bear face spurdo meme"),
    ("distracted_boyfriend", "general", "man looking back at another woman while girlfriend looks angry stock photo meme"),
    ("drake_meme", "general", "two panel reject and approve yellow jacket drake meme template"),
    ("woman_yelling_at_cat", "general", "two panel crying woman pointing at white cat at dinner table meme"),
    ("expanding_brain_meme", "general", "multi panel glowing x-ray brain intelligence meme"),
    ("change_my_mind_meme", "general", "man sitting at outdoor table with change my mind banner meme"),
    ("surprised_pikachu", "character", "open mouth shocked yellow pikachu face meme"),
    ("stonks", "general", "3d mannequin head in suit in front of rising stock arrow stonks meme"),
    ("this_is_fine_dog", "general", "cartoon dog with hat drinking coffee in burning room fire meme"),
    ("hide_the_pain_harold", "character", "older white bearded man forcing awkward painful smile stock photo meme"),
    ("roll_safe", "general", "man tapping temple head smiling smart thinking meme"),
    ("uno_reverse_card", "general", "colorful uno reverse playing card"),

    // --- 2. Platform Screenshots, UI & Documents ---
    ("screenshot", "general", "computer desktop or mobile phone screen capture"),
    ("discord_screenshot", "general", "dark theme Discord chat messages channel user interface screenshot"),
    ("twitter_screenshot", "general", "Twitter or X social media post tweet reply screenshot"),
    ("reddit_screenshot", "general", "Reddit post upvote comment thread screenshot"),
    ("4chan_screenshot", "general", "beige or dark 4chan imageboard thread post screenshot"),
    ("youtube_screenshot", "general", "YouTube video player comments or thumbnail interface screenshot"),
    ("tiktok_screenshot", "general", "vertical TikTok mobile video overlay UI screenshot"),
    ("instagram_screenshot", "general", "Instagram photo post or story mobile UI screenshot"),
    ("twitch_stream", "general", "live gaming stream with webcam overlay and Twitch chat"),
    ("chat_log", "general", "direct messaging SMS WhatsApp or Telegram chat bubbles conversation"),
    ("code_editor", "general", "programming source code syntax highlighting in IDE editor"),
    ("terminal_console", "general", "command line terminal shell text window"),
    ("error_dialog", "general", "operating system popup error warning message box"),
    ("blue_screen_of_death", "general", "Windows blue crash screen of death error"),
    ("spreadsheet", "general", "rows and columns data table Excel spreadsheet"),
    ("infographic", "general", "educational graphic poster diagram with labels and icons"),
    ("chart_graph", "general", "statistical line chart bar graph or pie chart plot"),
    ("map", "general", "geographic world country or street map"),
    ("document_page", "general", "scanned printed text document page or PDF article"),
    ("receipt_invoice", "general", "paper shopping receipt or printed invoice bill"),
    ("news_headline", "general", "breaking news article headline or TV news chyron banner"),

    // --- 3. Gaming & Pop-Culture Franchises ---
    ("minecraft", "copyright", "blocky voxel cubes Minecraft video game world"),
    ("roblox", "copyright", "blocky plastic avatar character in Roblox game"),
    ("fortnite", "copyright", "colorful third person shooter Fortnite battle royale game"),
    ("grand_theft_auto", "copyright", "Grand Theft Auto GTA open world urban crime video game"),
    ("counter_strike", "copyright", "tactical first person shooter Counter-Strike FPS weapon view"),
    ("team_fortress_2", "copyright", "stylized cartoon mercenary Team Fortress 2 TF2 game"),
    ("half_life", "copyright", "Half-Life Gordon Freeman crowbar sci-fi FPS game"),
    ("garrys_mod", "copyright", "Source engine ragdoll sandbox Garry's Mod screenshot"),
    ("skyrim", "copyright", "The Elder Scrolls Skyrim snowy nordic fantasy RPG game"),
    ("fallout", "copyright", "post-apocalyptic wasteland Vault Boy power armor Fallout game"),
    ("elden_ring", "copyright", "dark golden fantasy boss battle Elden Ring Dark Souls RPG"),
    ("cyberpunk_2077", "copyright", "neon futuristic Night City Cyberpunk 2077 game"),
    ("halo", "copyright", "Master Chief green Mjolnir sci-fi Spartan armor Halo game"),
    ("doom_game", "copyright", "Doom Slayer fighting demons sci-fi gore FPS game"),
    ("call_of_duty", "copyright", "modern military first person shooter Call of Duty HUD"),
    ("league_of_legends", "copyright", "isometric MOBA arena League of Legends game"),
    ("valorant", "copyright", "stylized tactical hero shooter Valorant FPS game"),
    ("overwatch", "copyright", "colorful sci-fi hero shooter Overwatch game"),
    ("world_of_warcraft", "copyright", "stylized high fantasy MMORPG World of Warcraft"),
    ("among_us", "copyright", "colorful bean shaped astronaut crewmate Among Us game"),
    ("helldivers", "copyright", "armored sci-fi cape soldiers fighting alien bugs Helldivers"),
    ("warhammer_40k", "copyright", "massive power armor Space Marine grimdark Warhammer 40000"),
    ("super_mario", "copyright", "Nintendo Super Mario red cap plumber platformer"),
    ("the_legend_of_zelda", "copyright", "Link green tunic Hyrule fantasy Legend of Zelda"),
    ("pokemon", "copyright", "Nintendo Pokemon creatures anime or game"),
    ("sonic_the_hedgehog", "copyright", "blue spiky cartoon Sonic the Hedgehog character"),
    ("lego", "copyright", "plastic interlocking LEGO bricks and minifigures"),
    ("spongebob", "copyright", "yellow sea sponge SpongeBob SquarePants cartoon"),
    ("the_simpsons", "copyright", "yellow skinned cartoon family Homer Simpson Springfield"),
    ("family_guy", "copyright", "Peter Griffin animated sitcom Family Guy cartoon"),
    ("rick_and_morty", "copyright", "spiky blue hair scientist Rick and Morty sci-fi cartoon"),
    ("south_park", "copyright", "flat paper cutout style kids South Park cartoon"),
    ("shrek", "character", "green ogre Shrek animated movie character"),
    ("star_wars", "copyright", "lightsabers stormtroopers spaceships Star Wars universe"),
    ("darth_vader", "character", "black helmet cape Sith Lord Darth Vader"),
    ("lord_of_the_rings", "copyright", "Middle-earth hobbits ring fantasy Lord of the Rings movie"),
    ("breaking_bad", "copyright", "desert chemistry drama Breaking Bad TV series"),
    ("walter_white", "character", "bald goatee glasses Walter White Heisenberg"),
    ("american_psycho", "copyright", "Patrick Bateman suit 1980s office American Psycho movie"),
    ("batman", "character", "dark caped superhero Batman cowl"),
    ("joker", "character", "clown face paint green hair villain Joker"),
    ("spider_man", "character", "red and blue web pattern superhero Spider-Man"),
    ("homelander", "character", "blonde superhero in American flag cape Homelander"),
    ("godzilla", "character", "giant atomic kaiju monster lizard Godzilla"),

    // --- 4. Animals & Wildlife ---
    ("cat", "general", "domestic cat feline pet"),
    ("kitten", "general", "tiny baby kitten cat"),
    ("black_cat", "general", "black fur domestic cat"),
    ("orange_cat", "general", "ginger orange tabby cat"),
    ("dog", "general", "domestic dog canine pet"),
    ("pitbull", "general", "muscular short coat pitbull terrier dog"),
    ("shiba_inu", "general", "fluffy tan Japanese Shiba Inu dog"),
    ("golden_retriever", "general", "golden retriever or labrador dog"),
    ("german_shepherd", "general", "German shepherd police dog"),
    ("pug", "general", "wrinkled flat face small pug dog"),
    ("husky", "general", "blue eyed Siberian husky sled dog"),
    ("wolf", "general", "wild grey wolf canine"),
    ("fox", "general", "wild orange red fox"),
    ("bear", "general", "brown grizzly polar or black bear"),
    ("raccoon", "general", "masked bandit raccoon animal"),
    ("opossum", "general", "white faced screaming Virginia opossum"),
    ("capybara", "general", "chill brown rodent capybara"),
    ("hamster", "general", "small chubby pet hamster or guinea pig"),
    ("rabbit", "general", "long eared bunny rabbit"),
    ("monkey", "general", "monkey chimpanzee or orangutan primate"),
    ("gorilla", "general", "large silverback gorilla ape"),
    ("horse", "general", "horse stallion or pony"),
    ("cow", "general", "farm dairy cow or bull cattle"),
    ("duck", "general", "mallard or white duck waterfowl"),
    ("goose", "general", "white goose bird"),
    ("owl", "general", "nocturnal owl bird of prey"),
    ("eagle", "general", "bald eagle or hawk bird of prey"),
    ("penguin", "general", "black and white penguin bird"),
    ("frog", "general", "amphibian green frog or toad"),
    ("shark", "general", "underwater ocean shark"),

    // --- 5. Real-World Photography, Tech, Vehicles & Environments ---
    ("photograph", "general", "real life camera photograph"),
    ("selfie", "general", "person taking smartphone camera selfie"),
    ("cosplay_photo", "general", "real person wearing anime or game costume cosplay photo"),
    ("landscape", "general", "scenic natural outdoor landscape"),
    ("mountains", "general", "rocky or snow-capped mountain peaks"),
    ("beach_ocean", "general", "sandy beach sea waves ocean coast"),
    ("forest", "general", "dense green trees woods forest"),
    ("sunset", "general", "warm orange golden sunset or sunrise sky"),
    ("night_sky", "general", "starry night sky moon or milky way"),
    ("snow_winter", "general", "snow covered winter outdoors"),
    ("cityscape", "general", "urban skyline tall buildings street architecture"),
    ("cyberpunk_city", "general", "rainy neon futuristic cyberpunk street night"),
    ("indoors", "general", "interior room inside a building"),
    ("pc_setup", "general", "desktop computer monitors RGB gaming desk setup"),
    ("mechanical_keyboard", "general", "custom keycaps mechanical computer keyboard"),
    ("circuit_board", "general", "electronic PCB motherboard computer hardware"),
    ("smartphone", "general", "hand holding modern mobile smartphone"),
    ("car", "general", "automobile passenger car vehicle"),
    ("sports_car", "general", "sleek supercar or tuned sports car"),
    ("motorcycle", "general", "motorbike or sport motorcycle"),
    ("train", "general", "railway locomotive or subway train"),
    ("airplane", "general", "commercial airliner or propeller aircraft"),
    ("fighter_jet", "general", "supersonic military fighter jet aircraft"),
    ("helicopter", "general", "flying rotorcraft helicopter"),
    ("tank", "general", "armored military battle tank vehicle"),
    ("military_soldier", "general", "camouflage tactical helmet military soldier"),
    ("firearm", "general", "rifle pistol handgun firearm weapon"),
    ("astronaut", "general", "astronaut in spacesuit in outer space"),
    ("robot_mecha", "general", "mechanical humanoid robot or giant mecha"),
    ("skeleton_skull", "general", "human skull or skeleton bones"),
    ("explosion", "general", "fiery blast smoke explosion"),
    ("food", "general", "plated meal dish food photography"),
    ("pizza", "general", "melted cheese pepperoni pizza"),
    ("burger", "general", "cheeseburger sandwich and fries"),
    ("coffee", "general", "cup or mug of coffee"),
    ("wallpaper", "general", "high resolution wide desktop background wallpaper"),

    // --- 6. Visual Mediums & Historical / Public Figures ---
    ("3d_render", "general", "3d CGI Blender or Unreal Engine rendered image"),
    ("pixel_art", "general", "retro 8-bit or 16-bit pixel art sprite scene"),
    ("oil_painting", "general", "traditional brush stroke canvas oil painting"),
    ("watercolor", "general", "soft wash watercolor painting"),
    ("sketch", "general", "hand drawn pencil ink or charcoal line sketch"),
    ("comic", "general", "western comic strip panels with speech bubbles"),
    ("manga", "general", "black and white Japanese manga comic panels"),
    ("sci_fi", "general", "futuristic science fiction spaceships and tech"),
    ("dark_fantasy", "general", "grim gothic dark fantasy monsters and ruins"),
    ("medieval_knight", "general", "plate armor sword medieval knight"),
    ("world_war_2", "general", "1940s World War II soldiers vehicles historical scene"),
    ("historical_photo", "general", "vintage monochrome black and white archival historical photograph"),
    ("adolf_hitler", "character", "1930s archival photo or caricature of Adolf Hitler"),
    ("joseph_stalin", "character", "archival photo of Soviet leader Joseph Stalin with mustache"),
    ("donald_trump", "character", "photo of US politician Donald Trump"),
    ("joe_biden", "character", "photo of US politician Joe Biden"),
    ("elon_musk", "character", "photo of tech entrepreneur Elon Musk"),
    ("vladimir_putin", "character", "photo of Russian politician Vladimir Putin"),
    ("albert_einstein", "character", "wild white hair physicist Albert Einstein"),
];

pub fn builtin_concepts_count() -> usize {
    BUILTIN_CONCEPTS.len()
}

pub fn parse_custom_concepts(custom_text: &str) -> Vec<ConceptSpec> {
    let mut specs = Vec::new();
    let mut seen = HashSet::new();

    for line in custom_text.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }

        let (raw_tag, raw_desc) = if let Some((l, r)) = trimmed.split_once('=') {
            (l.trim(), Some(r.trim()))
        } else if let Some((l, r)) = trimmed.split_once("->") {
            (l.trim(), Some(r.trim()))
        } else {
            (trimmed, None)
        };

        let tag = normalize_tag_name(raw_tag);
        if tag.is_empty() || !seen.insert(tag.clone()) {
            continue;
        }

        let desc = match raw_desc.filter(|d| !d.is_empty()) {
            Some(d) => d.to_string(),
            None => raw_tag.replace('_', " "),
        };
        let min_ocr_chars = min_ocr_chars_for_tag(&tag);
        specs.push(ConceptSpec {
            tag,
            category: "general".to_string(),
            prompt: format!("this is a photo or illustration of {desc}."),
            is_custom: true,
            min_ocr_chars,
        });
    }
    specs
}

pub fn build_all_concept_specs(custom_text: &str) -> Vec<ConceptSpec> {
    let custom = parse_custom_concepts(custom_text);
    let mut seen: HashSet<String> = custom.iter().map(|c| c.tag.clone()).collect();
    let mut all = Vec::with_capacity(BUILTIN_CONCEPTS.len() + custom.len());

    // Custom user entries take priority over built-in ones if same tag slug is overridden
    all.extend(custom);

    for &(tag, cat, desc) in BUILTIN_CONCEPTS {
        if seen.insert(tag.to_string()) {
            all.push(ConceptSpec {
                tag: tag.to_string(),
                category: cat.to_string(),
                prompt: format!("this is a photo of {desc}."),
                is_custom: false,
                min_ocr_chars: min_ocr_chars_for_tag(tag),
            });
        }
    }
    all
}

fn compute_specs_fnv64(model_id: &str, specs: &[ConceptSpec]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    let feed = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= b as u64;
            *h = h.wrapping_mul(0x100000001b3);
        }
    };
    feed(&mut hash, CACHE_MAGIC);
    feed(&mut hash, model_id.as_bytes());
    feed(&mut hash, &[0xff]);
    for s in specs {
        feed(&mut hash, s.tag.as_bytes());
        feed(&mut hash, &[0]);
        feed(&mut hash, s.category.as_bytes());
        feed(&mut hash, &[0]);
        feed(&mut hash, s.prompt.as_bytes());
        feed(&mut hash, &[s.is_custom as u8, 0xfe]);
    }
    hash
}

fn cache_file_path(cache_dir: &Path, model_id: &str, hash: u64) -> PathBuf {
    cache_dir.join(format!("concepts_{model_id}_{hash:016x}.bin"))
}

pub fn try_load_cached_concepts(
    cache_dir: &Path,
    model_id: &str,
    specs: &[ConceptSpec],
) -> Option<Vec<CompiledConcept>> {
    let hash = compute_specs_fnv64(model_id, specs);
    let path = cache_file_path(cache_dir, model_id, hash);
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf).ok()?;

    if buf.len() < 16 || &buf[0..8] != CACHE_MAGIC {
        return None;
    }
    let count = u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]) as usize;
    let dim = u32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]) as usize;
    if count != specs.len() || dim < 128 {
        return None;
    }
    let expected_bytes = 16 + count * dim * 4;
    if buf.len() != expected_bytes {
        return None;
    }

    let mut out = Vec::with_capacity(count);
    let mut offset = 16;
    for spec in specs {
        let mut emb = Vec::with_capacity(dim);
        for _ in 0..dim {
            let v = f32::from_le_bytes([
                buf[offset],
                buf[offset + 1],
                buf[offset + 2],
                buf[offset + 3],
            ]);
            emb.push(v);
            offset += 4;
        }
        out.push(CompiledConcept {
            tag: spec.tag.clone(),
            category: spec.category.clone(),
            is_custom: spec.is_custom,
            min_ocr_chars: spec.min_ocr_chars,
            embedding: emb,
        });
    }
    Some(out)
}

pub fn save_cached_concepts(
    cache_dir: &Path,
    model_id: &str,
    specs: &[ConceptSpec],
    compiled: &[CompiledConcept],
) -> Result<()> {
    if compiled.is_empty() || compiled.len() != specs.len() {
        return Ok(());
    }
    let dim = compiled[0].embedding.len();
    if dim == 0 || compiled.iter().any(|c| c.embedding.len() != dim) {
        return Ok(());
    }

    std::fs::create_dir_all(cache_dir)?;
    let hash = compute_specs_fnv64(model_id, specs);
    let dest = cache_file_path(cache_dir, model_id, hash);
    let tmp = dest.with_extension("bin.tmp");

    // Clean up older cache files for this same model_id so disk doesn't accumulate stale hashes
    let prefix = format!("concepts_{model_id}_");
    if let Ok(entries) = std::fs::read_dir(cache_dir) {
        for e in entries.flatten() {
            let fname = e.file_name().to_string_lossy().to_string();
            if fname.starts_with(&prefix) && e.path() != dest {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    let mut buf = Vec::with_capacity(16 + compiled.len() * dim * 4);
    buf.extend_from_slice(CACHE_MAGIC);
    buf.extend_from_slice(&(compiled.len() as u32).to_le_bytes());
    buf.extend_from_slice(&(dim as u32).to_le_bytes());
    for item in compiled {
        for &v in &item.embedding {
            buf.extend_from_slice(&v.to_le_bytes());
        }
    }

    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(&buf)?;
    f.flush()?;
    drop(f);
    let _ = std::fs::rename(&tmp, &dest);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_custom_concepts_parsing_and_disk_cache_roundtrip() {
        let custom = "\
            # My custom tags
            pitbull
            my_car = red Mazda MX-5 sports car
            pepe_the_frog = rare golden pepe frog
        ";
        let specs = build_all_concept_specs(custom);
        assert!(specs.len() >= 175);

        let pit = specs.iter().find(|s| s.tag == "pitbull").unwrap();
        assert!(pit.is_custom);

        let pepe = specs.iter().find(|s| s.tag == "pepe_the_frog").unwrap();
        assert!(pepe.is_custom);
        assert!(pepe.prompt.contains("rare golden pepe frog"));

        let tmp = tempfile::tempdir().unwrap();
        let fake_compiled: Vec<CompiledConcept> = specs
            .iter()
            .map(|s| CompiledConcept {
                tag: s.tag.clone(),
                category: s.category.clone(),
                is_custom: s.is_custom,
                min_ocr_chars: s.min_ocr_chars,
                embedding: vec![0.25f32; 256],
            })
            .collect();

        let chan = specs.iter().find(|s| s.tag == "4chan_screenshot").unwrap();
        assert!(chan.min_ocr_chars >= 10);
        assert_eq!(pepe.min_ocr_chars, 0);

        save_cached_concepts(tmp.path(), "siglip2_so400m", &specs, &fake_compiled).unwrap();
        let loaded = try_load_cached_concepts(tmp.path(), "siglip2_so400m", &specs)
            .expect("cache should load");
        assert_eq!(loaded.len(), specs.len());
        assert_eq!(loaded[0].embedding.len(), 256);

        // Changing model_id must miss the cache (model-agnostic isolation)
        assert!(try_load_cached_concepts(tmp.path(), "siglip2_giant", &specs).is_none());
    }

    #[test]
    fn test_ocr_text_gate_prunes_false_ui_screenshot_tags() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        crate::db::schema::init_schema(&conn).unwrap();
        conn.execute("INSERT INTO folders (id, path) VALUES (1, 'C:\\Art')", [])
            .unwrap();
        conn.execute(
            "INSERT INTO images (id, folder_id, file_path, file_name, original_name, sha256)
             VALUES (1, 1, 'C:\\Art\\2b.png', '2b.png', '2b.png', 'sha')",
            [],
        )
        .unwrap();

        let t_4chan = crate::db::ensure_tag(&conn, "4chan_screenshot", "general").unwrap();
        let t_pepe = crate::db::ensure_tag(&conn, "pepe_the_frog", "character").unwrap();
        let t_confirmed_ui = crate::db::ensure_tag(&conn, "discord_screenshot", "general").unwrap();

        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
             VALUES (1, ?1, 'searchable_suggestion', 'siglip2', 0.58)",
            rusqlite::params![t_4chan],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
             VALUES (1, ?1, 'searchable_suggestion', 'siglip2', 0.80)",
            rusqlite::params![t_pepe],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO image_tags (image_id, tag_id, status, source, confidence)
             VALUES (1, ?1, 'confirmed', 'siglip2', 1.0)",
            rusqlite::params![t_confirmed_ui],
        )
        .unwrap();

        // Textless image (0 OCR chars) -> 4chan_screenshot removed, pepe_the_frog & confirmed tag preserved
        let removed = prune_text_gated_siglip_tags_for_image(&conn, 1, 0).unwrap();
        assert_eq!(removed, 1);

        let remaining: Vec<String> = conn
            .prepare("SELECT t.name FROM image_tags it JOIN tags t ON t.id = it.tag_id WHERE it.image_id = 1 ORDER BY t.name")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .flatten()
            .collect();
        assert_eq!(remaining, vec!["discord_screenshot", "pepe_the_frog"]);
    }
}
