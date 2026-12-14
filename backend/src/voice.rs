//! Saisie vocale (bêta) : la personne parle, Gemini (Google) écoute et rend
//! directement une liste structurée — produits à créer, ou articles à mettre
//! au panier. L'interface montre toujours un aperçu modifiable avant d'agir.
//!
//! Clé : fichier `cle-gemini.txt` du dossier de données (réglée dans
//! Paramètres), sinon variable d'environnement GEMINI_API_KEY. Elle reste sur
//! la caisse principale : l'interface et les téléphones ne la voient jamais.
//!
//! Rapidité : deux modèles « Flash-Lite » sont interrogés en même temps, la
//! première réponse valide est gardée ; un second essai est fait si Google
//! répond « surchargé » ou « trop de demandes ».

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const KEY_FILE: &str = "cle-gemini.txt";
/// Interrogés en même temps (chacun a son propre quota gratuit) : le plus rapide l'emporte.
const DEFAULT_MODELS: &[&str] = &["gemini-3.1-flash-lite", "gemini-3.5-flash-lite", "gemini-flash-lite-latest"];
/// Temps maximal d'une demande à Google (secondes).
const MAX_TIME: u64 = 15;
/// Enregistrement : 2 minutes au plus (WAV 16 kHz mono ≈ 3,8 Mo).
pub const MAX_AUDIO_BASE64: usize = 6 * 1024 * 1024;

pub fn key(data_dir: &Path) -> Option<(String, &'static str)> {
    if let Some(k) = std::fs::read_to_string(data_dir.join(KEY_FILE))
        .ok()
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
    {
        return Some((k, "parametres"));
    }
    std::env::var("GEMINI_API_KEY")
        .ok()
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
        .map(|k| (k, "environnement"))
}

pub fn save_key(data_dir: &Path, key: &str) -> Result<(), String> {
    let file = data_dir.join(KEY_FILE);
    if key.trim().is_empty() {
        let _ = std::fs::remove_file(&file);
        return Ok(());
    }
    std::fs::write(&file, key.trim()).map_err(|e| format!("Clé non enregistrée : {e}"))
}

fn models() -> Vec<String> {
    std::env::var("TT_GEMINI_MODELS")
        .ok()
        .map(|m| m.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect::<Vec<_>>())
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| DEFAULT_MODELS.iter().map(|s| s.to_string()).collect())
}

fn base_url() -> String {
    // TT_GEMINI_URL : autre adresse (tests).
    std::env::var("TT_GEMINI_URL").unwrap_or_else(|_| "https://generativelanguage.googleapis.com/v1beta".into())
}

fn curl() -> PathBuf {
    std::env::var_os("SystemRoot")
        .map(|r| PathBuf::from(r).join("System32").join("curl.exe"))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("curl.exe"))
}

/// Échec d'une demande : message pour la personne, et faut-il réessayer ?
struct Failure {
    message: String,
    retry: bool,
    status: u16,
}

/// Une demande à un modèle (bloquant). La clé passe par l'entrée standard de
/// curl, jamais par la ligne de commande.
fn call(model: &str, key: &str, body_file: &Path) -> Result<Value, Failure> {
    let url = format!("{}/models/{model}:generateContent", base_url());
    let quote = |s: &str| s.replace('\\', "/").replace('"', "");
    let config = format!(
        "url = \"{}\"\nheader = \"Content-Type: application/json\"\nheader = \"x-goog-api-key: {}\"\n\
         data-binary = \"@{}\"\nwrite-out = \"\\n%{{http_code}}\"\n",
        quote(&url),
        quote(key),
        quote(&body_file.to_string_lossy()),
    );
    let mut cmd = Command::new(curl());
    cmd.args(["-sS", "--max-time", &MAX_TIME.to_string(), "-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let fail = |message: String, retry: bool, status: u16| Failure { message, retry, status };
    let mut child = cmd.spawn().map_err(|e| fail(format!("curl introuvable : {e}"), false, 0))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| fail(e.to_string(), true, 0))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", ""));
    let status: u16 = code.trim().parse().unwrap_or(0);
    if status == 0 {
        let why = String::from_utf8_lossy(&out.stderr);
        let why = if why.contains("timed out") || why.contains("Timeout") {
            "Google n'a pas répondu à temps.".to_string()
        } else {
            "Pas de connexion à Internet (la saisie vocale en a besoin).".to_string()
        };
        return Err(fail(why, true, 0));
    }
    let value: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        let google = value["error"]["message"].as_str().unwrap_or("").to_string();
        return Err(match status {
            400 if google.to_ascii_lowercase().contains("api key") => {
                fail("Clé Gemini refusée par Google : vérifiez-la dans Paramètres.".into(), false, status)
            }
            401 | 403 => fail("Clé Gemini refusée par Google : vérifiez-la dans Paramètres.".into(), false, status),
            404 => fail(format!("Modèle {model} indisponible."), true, status),
            429 => fail(
                "Limite gratuite de Gemini atteinte pour le moment (trop de demandes par minute). Réessayez dans quelques secondes."
                    .into(),
                true,
                status,
            ),
            500..=599 => fail("Gemini est surchargé en ce moment. Réessayez dans quelques secondes.".into(), true, status),
            _ => fail(format!("Gemini a refusé la demande ({status}) : {google}"), false, status),
        });
    }
    let answer: String = value["candidates"][0]["content"]["parts"]
        .as_array()
        .map(|parts| parts.iter().filter_map(|p| p["text"].as_str()).collect())
        .unwrap_or_default();
    serde_json::from_str::<Value>(&answer)
        .map_err(|_| fail("Réponse de Gemini incomplète.".into(), true, status))
}

/// Interroge les modèles en même temps ; la première réponse valide l'emporte.
/// Renvoie (réponse, durée en ms, modèle).
fn ask(key: &str, request: &Value) -> Result<(Value, u128, String), String> {
    let start = Instant::now();
    let mut body_file = std::env::temp_dir();
    let mut id = [0u8; 8];
    let _ = getrandom::getrandom(&mut id);
    body_file.push(format!("tt-voix-{}.json", id.iter().map(|b| format!("{b:02x}")).collect::<String>()));
    std::fs::write(&body_file, serde_json::to_vec(request).unwrap_or_default()).map_err(|e| e.to_string())?;
    let body_file = std::sync::Arc::new(body_file);

    let mut last = String::from("Gemini n'a pas répondu.");
    let mut result = Err(String::new());
    for round in 0..2 {
        let (tx, rx) = mpsc::channel();
        let list = models();
        for model in &list {
            let (tx, model, key, file) = (tx.clone(), model.clone(), key.to_string(), body_file.clone());
            std::thread::spawn(move || {
                let t0 = Instant::now();
                let r = call(&model, &key, &file);
                if std::env::var_os("TT_VOICE_DEBUG").is_some() {
                    let what = match &r { Ok(_) => "ok".to_string(), Err(f) => format!("erreur {}", f.status) };
                    eprintln!("[voix] {model} : {} ms, {what}", t0.elapsed().as_millis());
                }
                let _ = tx.send((model, r));
            });
        }
        drop(tx);
        let mut retry = false;
        let mut done = false;
        for (model, r) in rx.iter() {
            match r {
                Ok(v) => {
                    result = Ok((v, start.elapsed().as_millis(), model));
                    done = true;
                    break;
                }
                Err(f) => {
                    retry |= f.retry;
                    // Message le plus utile : clé refusée > limite > surcharge.
                    if f.status != 404 || last.is_empty() {
                        last = f.message;
                    }
                }
            }
        }
        if done || !retry || round == 1 || start.elapsed() > Duration::from_secs(MAX_TIME) {
            break;
        }
        std::thread::sleep(Duration::from_millis(700));
    }
    // Le fichier est lu par curl au démarrage : il peut être retiré dès qu'une réponse est là.
    let file = body_file.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(MAX_TIME + 2));
        let _ = std::fs::remove_file(file.as_path());
    });
    match result {
        Ok(r) => Ok(r),
        Err(_) => Err(last),
    }
}

/// Accents parfois rendus en entités HTML (« Th&eacute; ») : remis en clair.
fn clean(s: &str) -> String {
    let mut out = s.trim().to_string();
    for (from, to) in [
        ("&eacute;", "é"), ("&egrave;", "è"), ("&ecirc;", "ê"), ("&euml;", "ë"), ("&agrave;", "à"), ("&acirc;", "â"),
        ("&ccedil;", "ç"), ("&icirc;", "î"), ("&iuml;", "ï"), ("&ocirc;", "ô"), ("&ucirc;", "û"), ("&ugrave;", "ù"),
        ("&oelig;", "œ"), ("&Eacute;", "É"), ("&#39;", "'"), ("&apos;", "'"), ("&rsquo;", "'"), ("&quot;", "\""),
        ("&amp;", "&"),
    ] {
        out = out.replace(from, to);
    }
    out
}

fn request(prompt: String, schema: Value, audio: Option<(&str, &str)>, text: Option<&str>) -> Value {
    let mut parts = Vec::new();
    if let Some((data, mime)) = audio {
        parts.push(json!({ "inlineData": { "mimeType": mime, "data": data } }));
    }
    if let Some(t) = text {
        parts.push(json!({ "text": format!("Phrase de la personne (déjà écrite, à la place de l'enregistrement) : « {t} »") }));
    }
    parts.push(json!({ "text": prompt }));
    json!({
        "contents": [{ "role": "user", "parts": parts }],
        "generationConfig": {
            "temperature": 0,
            "responseMimeType": "application/json",
            "responseSchema": schema,
            "thinkingConfig": { "thinkingLevel": "minimal" },
        },
    })
}

// ---------------------------------------------------------------------------
// Produits à créer
// ---------------------------------------------------------------------------

const PRODUCTS_PROMPT: &str = "Tu es l'assistant de saisie d'une caisse (buvette d'un club, en France).
Écoute l'enregistrement : la personne dicte des produits à créer, avec leur prix et leur stock.
Rends la liste des produits dans l'ordre où ils sont dits.

Règles :
- \"nom\" : nom court du produit, au singulier, avec une majuscule au début, comme sur une carte (ex. \"Coca\", \"Crêpe au sucre\", \"Bouteille d'eau\", \"Part de pizza\", \"Sandwich jambon-beurre\"). Garde tous les mots qui décrivent le produit, mais pas d'article (\"un\", \"des\") ni de quantité.
- \"prix\" : prix unitaire en euros (nombre décimal). \"deux euros cinquante\" = 2.5 ; \"50 centimes\" = 0.5 ; \"1€20\" = 1.2. null si aucun prix n'est dit pour ce produit.
- \"stock\" : quantité en stock (entier), seulement si elle est dite pour ce produit (\"stock 40\", \"avec 3 de stock\", \"un stock de 3\", \"vingt en stock\"). Le nombre placé avant le nom (\"1 Fanta\", \"3 Coca\", \"un thé\") n'est PAS le stock. null si le stock n'est pas dit.
- \"emoji\" : UN seul emoji qui représente le mieux le produit, pour son image (ex. Coca, Fanta, soda → 🥤 ; jus → 🧃 ; eau → 💧 ; bière → 🍺 ; vin → 🍷 ; café → ☕ ; thé → 🍵 ; chocolat chaud → ☕ ; M&M's, barre chocolatée, Kinder, Twix → 🍫 ; bonbons, Haribo → 🍬 ; sucette → 🍭 ; chips → 🥔 ; pop-corn → 🍿 ; crêpe → 🥞 ; gaufre → 🧇 ; gâteau → 🍰 ; cookie → 🍪 ; muffin → 🧁 ; donut → 🍩 ; croissant → 🥐 ; sandwich → 🥪 ; hot-dog → 🌭 ; pizza → 🍕 ; frites → 🍟 ; burger → 🍔 ; glace → 🍦 ; fruit → le fruit). Pour un objet (t-shirt 👕, casquette 🧢, peluche 🧸, ticket 🎟️...) l'emoji de l'objet.
- \"incertain\" : champs (\"nom\", \"prix\", \"stock\") dont tu n'es pas sûr (mot mal entendu, valeur ambiguë). Liste vide si tout est clair.
- Ne devine jamais une valeur non dite : mets null.
- \"transcription\" : ce que la personne a dit, mot pour mot.
- Texte brut (accents normaux, jamais d'entités HTML comme &eacute;).";

fn products_schema() -> Value {
    json!({
        "type": "OBJECT",
        "properties": {
            "transcription": { "type": "STRING" },
            "produits": {
                "type": "ARRAY",
                "items": {
                    "type": "OBJECT",
                    "properties": {
                        "nom": { "type": "STRING" },
                        "prix": { "type": "NUMBER", "nullable": true },
                        "stock": { "type": "INTEGER", "nullable": true },
                        "emoji": { "type": "STRING" },
                        "incertain": { "type": "ARRAY", "items": { "type": "STRING", "enum": ["nom", "prix", "stock"] } },
                    },
                    "required": ["nom", "prix", "stock", "emoji", "incertain"],
                    "propertyOrdering": ["nom", "prix", "stock", "emoji", "incertain"],
                },
            },
        },
        "required": ["transcription", "produits"],
        "propertyOrdering": ["transcription", "produits"],
    })
}

/// `existing` : noms des produits déjà en caisse ; `current` : aperçu en cours
/// (la personne peut le compléter ou le corriger en reparlant).
pub fn products(
    key: &str,
    audio: Option<(&str, &str)>,
    text: Option<&str>,
    existing: &[String],
    current: &[Value],
) -> Result<Value, String> {
    let mut prompt = PRODUCTS_PROMPT.to_string();
    if !existing.is_empty() {
        prompt.push_str(&format!(
            "\n\nProduits déjà en caisse : {}.\nSi un produit dicté est l'un d'eux, reprends exactement ce nom.",
            existing.join(" ; ")
        ));
    }
    if !current.is_empty() {
        prompt.push_str(&format!(
            "\n\nListe en cours (JSON) : {}\nLa personne peut compléter ou corriger cette liste (\"le thé à 1 euro\", \
             \"le stock des crêpes c'est 30\", \"enlève le coca\", \"ajoute aussi...\"). Rends la liste COMPLÈTE mise à jour : \
             garde tels quels les produits et valeurs dont elle ne parle pas.",
            serde_json::to_string(current).unwrap_or_default()
        ));
    }
    let (v, ms, model) = ask(key, &request(prompt, products_schema(), audio, text))?;
    let produits: Vec<Value> = v["produits"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p["nom"].as_str().map(|n| !n.trim().is_empty()).unwrap_or(false))
        .map(|p| {
            let prix = p["prix"].as_f64().filter(|x| x.is_finite() && *x >= 0.0).map(|x| (x * 100.0).round() / 100.0);
            json!({
                "nom": clean(p["nom"].as_str().unwrap_or("")),
                "prix": prix,
                "stock": p["stock"].as_i64().filter(|s| *s >= 0),
                // Un emoji fait quelques caractères au plus (avec ses variantes).
                "emoji": p["emoji"].as_str().map(|e| e.trim()).filter(|e| !e.is_empty() && e.chars().count() <= 8 && !e.chars().any(|c| c.is_ascii_alphanumeric())),
                "incertain": p["incertain"].as_array().cloned().unwrap_or_default(),
            })
        })
        .collect();
    Ok(json!({ "transcription": clean(v["transcription"].as_str().unwrap_or("")), "produits": produits, "ms": ms as u64, "modele": model }))
}

// ---------------------------------------------------------------------------
// Articles à mettre au panier
// ---------------------------------------------------------------------------

fn cart_prompt(products: &[(i64, String, String)]) -> String {
    let carte: Vec<String> = products.iter().map(|(id, name, price)| format!("{id} | {name} | {price} €")).collect();
    format!(
        "Tu es l'assistant d'une caisse (buvette d'un club, en France).
Écoute l'enregistrement : la personne dit ce que le client prend. Associe chaque demande à un produit de la carte.

Carte (id | nom | prix) :
{}

Règles :
- \"produit_id\" : id du produit de la carte correspondant (accepte pluriels, abréviations, synonymes proches : \"cocas\" = \"Coca\", \"eau\" = \"Bouteille d'eau\"). null si rien sur la carte ne correspond.
- \"entendu\" : le produit tel qu'il a été dit.
- \"quantite\" : nombre demandé (entier ; \"un\", \"une\" = 1). null si aucun nombre n'est dit : \"des gaufres\", \"du coca\", \"quelques crêpes\" → null (ne devine jamais).
- \"offert\" : true seulement si la personne dit que c'est offert / gratuit pour ce produit.
- \"incertain\" : true si tu n'es pas sûr de l'association ou de la quantité.
- Une ligne par produit demandé, dans l'ordre.
- \"transcription\" : ce que la personne a dit, mot pour mot.
- Texte brut (accents normaux, jamais d'entités HTML comme &eacute;).",
        carte.join("\n")
    )
}

fn cart_schema() -> Value {
    json!({
        "type": "OBJECT",
        "properties": {
            "transcription": { "type": "STRING" },
            "articles": {
                "type": "ARRAY",
                "items": {
                    "type": "OBJECT",
                    "properties": {
                        "entendu": { "type": "STRING" },
                        "produit_id": { "type": "INTEGER", "nullable": true },
                        "quantite": { "type": "INTEGER", "nullable": true },
                        "offert": { "type": "BOOLEAN" },
                        "incertain": { "type": "BOOLEAN" },
                    },
                    "required": ["entendu", "produit_id", "quantite", "offert", "incertain"],
                    "propertyOrdering": ["entendu", "produit_id", "quantite", "offert", "incertain"],
                },
            },
        },
        "required": ["transcription", "articles"],
        "propertyOrdering": ["transcription", "articles"],
    })
}

/// `products` : (id, nom, prix) des produits en vente.
pub fn cart(
    key: &str,
    audio: Option<(&str, &str)>,
    text: Option<&str>,
    products: &[(i64, String, String)],
) -> Result<Value, String> {
    let (v, ms, model) = ask(key, &request(cart_prompt(products), cart_schema(), audio, text))?;
    let ids: Vec<i64> = products.iter().map(|p| p.0).collect();
    let articles: Vec<Value> = v["articles"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|a| {
            // Un id hors de la carte est traité comme « non trouvé ».
            let id = a["produit_id"].as_i64().filter(|i| ids.contains(i));
            json!({
                "entendu": clean(a["entendu"].as_str().unwrap_or("")),
                "produit_id": id,
                "quantite": a["quantite"].as_i64().filter(|q| *q > 0),
                "offert": a["offert"].as_bool().unwrap_or(false),
                "incertain": a["incertain"].as_bool().unwrap_or(false) || (id.is_none() && !a["produit_id"].is_null()),
            })
        })
        .collect();
    Ok(json!({ "transcription": clean(v["transcription"].as_str().unwrap_or("")), "articles": articles, "ms": ms as u64, "modele": model }))
}
