// Page « Caisse de ce PC » (servie à part : la politique de sécurité
// interdit les scripts écrits dans la page).
const $ = (id) => document.getElementById(id);
let state = null;

async function api(path, body) {
  const r = await fetch("/__caisse/" + path, body === undefined ? {} : {
    method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body),
  });
  const data = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(data.detail || "Erreur " + r.status);
  return data;
}

function show(text, kind) {
  const m = $("msg");
  m.hidden = !text;
  m.className = "msg " + (kind || "");
  m.textContent = text || "";
}

function render() {
  const second = state.mode === "secondaire";
  $("my-address").textContent = state.adresse;
  $("address-line").hidden = second;
  $("tag-main").hidden = second;
  $("tag-second").hidden = !second;
  $("card-main").classList.toggle("current", !second);
  $("card-second").classList.toggle("current", second);
  $("use-main").textContent = second ? "Repasser ce PC en caisse principale" : "Ce PC est la caisse principale";
  $("use-main").disabled = !second;
  const host = (state.principale || "").replace("http://", "");
  $("state").classList.toggle("off", second && !state.connecte);
  renderPostes();
  const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;" })[c]);
  $("state-text").innerHTML = second
    ? (state.connecte
        ? `<b>Caisse secondaire</b>, connectée à la caisse principale <code>${esc(host)}</code>.`
        : `<b>Caisse secondaire</b> : la caisse principale <code>${esc(host)}</code> ne répond pas. Vérifiez qu'elle est allumée, TicketTwirling ouvert, sur le même réseau.`)
    : `<b>Caisse principale</b> (${esc(state.nom)}) : ce PC garde la base de données.`;
}

function renderPostes() {
  const box = $("postes");
  box.innerHTML = "";
  for (const p of state.postes || []) {
    const div = document.createElement("div");
    div.className = "poste";
    const head = document.createElement("div");
    head.className = "head";
    head.textContent = p.nom;
    const tag = document.createElement("span");
    tag.className = "tag";
    tag.textContent = (p.role === "principale" ? "caisse principale" : "caisse secondaire") +
      (p.nom === state.ce_pc ? " · ce PC" : "");
    head.append(tag);
    if (!p.en_ligne) {
      const off = document.createElement("span");
      off.className = "off";
      off.textContent = "déconnectée";
      head.append(off);
    }
    const ul = document.createElement("ul");
    const list = p.imprimantes || [];
    for (const i of list) {
      const li = document.createElement("li");
      li.textContent = (i.label || i.name) + (i.offline ? " (hors ligne)" : "");
      ul.append(li);
    }
    if (!list.length) {
      const li = document.createElement("li");
      li.textContent = "Aucune imprimante";
      ul.append(li);
    }
    div.append(head, ul);
    box.append(div);
  }
}

async function refresh() {
  state = await api("etat");
  render();
}

// Le changement de base déconnecte l'utilisateur (comptes et événements de l'autre base).
function restart() {
  for (const k of ["pos_auth_token", "pos_auth_user", "pos_auth_role", "pos_current_event"]) localStorage.removeItem(k);
  location.href = "/";
}

async function connect(url, name) {
  show("");
  try {
    const info = await api("tester", { url });
    const label = info.nom ? `${info.nom} (${info.url.replace("http://", "")})` : info.url;
    let warn = "";
    if (!info.meme_version)
      warn = `\n\nAttention : la caisse principale est en version ${info.version}, ce PC en version ${state.version}. ` +
             "Mettez-les à la même version avec le bouton « Mettre à jour ».";
    if (!confirm(`Connecter ce PC à la caisse principale ${label} ?\n\n` +
                 "Il utilisera sa base de données (produits, stock, ventes) et imprimera sur l'imprimante de ce PC. " +
                 "Les données propres à ce PC sont conservées." + warn)) return;
    await api("choisir", { mode: "secondaire", url: info.url });
    restart();
  } catch (e) {
    show(e.message, "err");
  }
}

$("search").onclick = async () => {
  const btn = $("search");
  btn.disabled = true;
  btn.textContent = "Recherche…";
  show("");
  $("found").innerHTML = "";
  try {
    const list = await api("chercher", {});
    if (!list.length) {
      show("Aucune caisse principale trouvée sur le réseau.\n\nVérifiez qu'elle est allumée avec TicketTwirling ouvert, " +
           "puis réessayez, ou tapez son adresse ci-dessous.", "warn");
    }
    for (const c of list) {
      const item = document.createElement("div");
      item.className = "item";
      const text = document.createElement("div");
      text.innerHTML = "<b></b><small></small>";
      text.querySelector("b").textContent = c.nom || "Caisse";
      text.querySelector("small").textContent = c.url.replace("http://", "") + " · version " + c.version +
        (c.meme_version ? "" : " (différente de ce PC)");
      const b = document.createElement("button");
      b.textContent = "Se connecter";
      b.onclick = () => connect(c.url);
      item.append(text, b);
      $("found").append(item);
    }
  } catch (e) {
    show(e.message, "err");
  } finally {
    btn.disabled = false;
    btn.textContent = "Rechercher à nouveau";
  }
};

$("connect-manual").onclick = () => {
  const v = $("manual").value.trim();
  if (!v) return show("Tapez l'adresse de la caisse principale (ex. 192.168.1.20).", "err");
  connect(v);
};
$("manual").addEventListener("keydown", (e) => { if (e.key === "Enter") $("connect-manual").click(); });

$("use-main").onclick = async () => {
  if (!confirm("Repasser ce PC en caisse principale ?\n\nIl utilisera de nouveau sa propre base de données " +
               "(celle qu'il avait avant de devenir caisse secondaire).")) return;
  try {
    await api("choisir", { mode: "principale" });
    restart();
  } catch (e) {
    show(e.message, "err");
  }
};

$("back").onclick = () => { location.href = "/"; };

refresh().catch((e) => show(e.message, "err"));
setInterval(() => refresh().catch(() => {}), 3000);
