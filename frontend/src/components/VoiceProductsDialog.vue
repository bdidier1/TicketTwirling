<template>
  <v-dialog :model-value="modelValue" max-width="760" persistent @update:model-value="close">
    <v-card class="voice-card voice-card--products">
      <div class="voice-head voice-head--products">
        <div class="voice-head-icon"><v-icon size="26" color="white">mdi-package-variant-plus</v-icon></div>
        <div class="voice-head-text">
          <div class="voice-head-title">Créer des produits en vocal <span class="beta-badge beta-badge--light">bêta</span></div>
          <div class="voice-head-sub">Ce que vous dites devient des <strong>produits de la caisse</strong> (nom, prix, stock). Rien n'est vendu.</div>
        </div>
      </div>

      <v-card-text class="pa-4">
        <div v-if="notConfigured" class="danger-banner">
          La saisie vocale n'est pas configurée : un administrateur doit enregistrer une clé Gemini dans
          <RouterLink to="/settings" @click="close">Paramètres</RouterLink>.
        </div>

        <VoiceListening
          v-if="voice.phase.value !== 'idle'"
          mode="products"
          :phase="voice.phase.value"
          :level="voice.level.value"
          :elapsed="voice.elapsed.value"
          :seconds="voice.seconds.value"
          :hint="rows.length
            ? 'Complétez ou corrigez : « le thé à 1 euro », « le stock des crêpes c\'est 30 », « enlève le coca »…'
            : 'Exemple : « met coca à 1€ avec un stock de 24, des crêpes à 2 euros 50, stock 40, etc... »'"
          @finish="voice.finish"
          @cancel="voice.cancel"
        />

        <template v-else>
          <div v-if="voice.error.value" class="danger-banner">{{ voice.error.value }}</div>
          <p v-if="transcription" class="heard">« {{ transcription }} »<span v-if="ms" class="ms"> · {{ (ms / 1000).toFixed(1) }} s</span></p>

          <div v-if="rows.length" class="table-scroll">
            <table class="table-card preview">
              <thead>
                <tr><th>Image</th><th>Produit</th><th>Prix (€)</th><th>Stock</th><th></th></tr>
              </thead>
              <tbody>
                <tr v-for="(row, i) in rows" :key="row.key">
                  <td data-label="Image" class="img-cell">
                    <button
                      class="thumb"
                      :title="row.emoji ? 'Changer l\'image' : 'Ajouter une image'"
                      @click="row.editEmoji = !row.editEmoji"
                    >
                      <img v-if="row.emoji" :src="emojiPreview(row.emoji)" alt="" />
                      <v-icon v-else size="20" color="grey">mdi-image-plus</v-icon>
                    </button>
                    <input
                      v-if="row.editEmoji"
                      v-model="row.emoji"
                      class="emoji-input"
                      maxlength="8"
                      placeholder="emoji"
                      title="Tapez ou collez un emoji (touche Windows + point) ; videz pour aucune image"
                      @keydown.enter="row.editEmoji = false"
                      @blur="row.editEmoji = false; row.emoji = (row.emoji || '').trim()"
                    />
                  </td>
                  <td data-label="Produit">
                    <div class="cell">
                      <input v-model="row.nom" @input="row.flags.nom = ''" />
                      <span v-if="row.flags.nom" class="ask" :title="row.flags.nom">?</span>
                    </div>
                    <small v-if="existingOf(row)" class="exists">
                      Déjà en caisse : {{ row.stock || 0 }} ajouté(s) au stock{{ row.flags.prix ? '' : ', prix mis à jour' }}
                    </small>
                    <small v-else-if="!(Number(row.prix) > 0)" class="no-price">Sans prix : créé à 0 €, à compléter</small>
                    <small v-if="row.error" class="row-error">{{ row.error }}</small>
                  </td>
                  <td data-label="Prix (€)">
                    <div class="cell">
                      <input v-model="row.prix" type="number" min="0" step="0.1" inputmode="decimal" @input="row.flags.prix = ''" />
                      <span v-if="row.flags.prix" class="ask" :title="row.flags.prix">?</span>
                    </div>
                  </td>
                  <td data-label="Stock">
                    <div class="cell">
                      <input v-model="row.stock" type="number" min="0" step="1" inputmode="numeric" @input="row.flags.stock = ''" />
                      <span v-if="row.flags.stock" class="ask" :title="row.flags.stock">?</span>
                    </div>
                  </td>
                  <td>
                    <button class="icon-btn" title="Retirer cette ligne" @click="rows.splice(i, 1)">
                      <v-icon size="18">mdi-close</v-icon>
                    </button>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
          <p v-if="rows.length && hasFlags" class="legend">
            <span class="ask">?</span> information non dite ou mal comprise : valeur par défaut 0, à vérifier.
            Corrigez à la main ou reparlez.
          </p>
          <button v-if="rows.length" class="link-btn" @click="addRow"><v-icon size="16">mdi-plus</v-icon> Ajouter une ligne</button>

          <div class="text-mode">
            <input v-model="typed" placeholder="Ou écrivez la phrase ici…" @keydown.enter="analyseText" />
            <button class="secondary" :disabled="!typed.trim() || busy" @click="analyseText">Analyser</button>
          </div>
          <div v-if="saveError" class="danger-banner" style="margin-top:0.75rem">{{ saveError }}</div>
        </template>
      </v-card-text>

      <v-card-actions v-if="voice.phase.value === 'idle'" class="vactions">
        <button class="secondary" @click="close">Annuler</button>
        <span style="flex:1" />
        <button class="secondary" :disabled="busy || notConfigured" @click="voice.listen">
          <v-icon size="16">mdi-microphone</v-icon> {{ rows.length ? 'Compléter en vocal' : 'Parler' }}
        </button>
        <button class="btn-voice-products" :disabled="!rows.length || busy" @click="confirm">
          <v-icon size="16">{{ busy ? 'mdi-loading mdi-spin' : 'mdi-package-variant-plus' }}</v-icon>
          Créer {{ rows.length }} produit{{ rows.length > 1 ? 's' : '' }}
        </button>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup>
import { computed, ref, watch } from "vue";
import { RouterLink } from "vue-router";
import { voiceApi } from "../api/voice";
import { imagesApi } from "../api/images";
import { emojiFile, emojiPreview } from "../utils/emojiImage";
import { useVoiceCapture } from "../utils/useVoiceCapture";
import VoiceListening from "./VoiceListening.vue";

const props = defineProps({
  modelValue: { type: Boolean, default: false },
  eventId: { type: Number, default: null },
  products: { type: Array, default: () => [] },
});
const emit = defineEmits(["update:modelValue", "done"]);

const rows = ref([]);
const transcription = ref("");
const ms = ref(0);
const typed = ref("");
const busy = ref(false);
const saveError = ref("");
const notConfigured = ref(false);
let keySeq = 0;

const voice = useVoiceCapture((audio) => analyse({ audio, mime: "audio/wav" }));

const norm = (s) =>
  String(s || "").toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "").replace(/[^a-z0-9]/g, "").replace(/s$/, "");

function existingOf(row) {
  const n = norm(row.nom);
  return n ? props.products.find((p) => norm(p.name) === n) : null;
}

const hasFlags = computed(() => rows.value.some((r) => r.flags.nom || r.flags.prix || r.flags.stock));

function toRow(p) {
  const doubt = new Set(p.incertain || []);
  return {
    key: ++keySeq,
    nom: p.nom || "",
    prix: p.prix ?? 0,
    stock: p.stock ?? 0,
    emoji: p.emoji || "",
    editEmoji: false,
    error: "",
    flags: {
      nom: doubt.has("nom") ? "Nom mal compris : à vérifier" : "",
      prix: p.prix == null ? "Prix non dit : 0 par défaut" : doubt.has("prix") ? "Prix incertain : à vérifier" : "",
      stock: p.stock == null ? "Stock non dit : 0 par défaut" : doubt.has("stock") ? "Stock incertain : à vérifier" : "",
    },
  };
}

// Liste actuelle envoyée avec une nouvelle dictée (pour compléter/corriger).
function currentList() {
  return rows.value.map((r) => ({
    nom: r.nom,
    prix: r.flags.prix.startsWith("Prix non dit") ? null : Number(r.prix),
    stock: r.flags.stock.startsWith("Stock non dit") ? null : Number(r.stock),
    emoji: r.emoji || null,
  }));
}

async function analyse(input) {
  saveError.value = "";
  const { data } = await voiceApi.products({ ...input, event_id: props.eventId, current: currentList() });
  transcription.value = data.transcription || "";
  ms.value = data.ms || 0;
  rows.value = (data.produits || []).map(toRow);
  if (!rows.value.length) voice.error.value = "Aucun produit compris. Réessayez en donnant le nom, le prix et le stock.";
}

async function analyseText() {
  if (!typed.value.trim() || busy.value) return;
  busy.value = true;
  voice.error.value = "";
  try {
    await analyse({ text: typed.value.trim() });
    typed.value = "";
  } catch (e) {
    voice.error.value = e?.response?.data?.detail || "Analyse impossible.";
  } finally {
    busy.value = false;
  }
}

function addRow() {
  rows.value.push(toRow({ nom: "", prix: null, stock: null }));
}

async function confirm() {
  saveError.value = "";
  // Seules les valeurs impossibles bloquent : un prix non dit donne 0 € (à
  // compléter ensuite), tout le reste est créé.
  let ok = true;
  for (const r of rows.value) {
    r.error = "";
    const price = Number(String(r.prix).replace(",", "."));
    const stock = Number(r.stock);
    if (r.nom.trim().length < 2) r.error = "Nom trop court (2 caractères au moins).";
    else if (String(r.prix).trim() !== "" && (!Number.isFinite(price) || price < 0)) r.error = "Prix invalide.";
    else if (String(r.stock).trim() !== "" && (!Number.isInteger(stock) || stock < 0)) r.error = "Stock invalide (nombre entier).";
    if (r.error) ok = false;
  }
  if (!ok) {
    saveError.value = "Corrigez les lignes en rouge (à la main ou en reparlant).";
    return;
  }
  busy.value = true;
  try {
    // Images : chaque emoji devient une image envoyée au serveur. Une image
    // qui échoue n'empêche pas de créer le produit.
    const produits = await Promise.all(
      rows.value.map(async (r) => {
        let image_url = null;
        const emoji = (r.emoji || "").trim();
        if (emoji && !existingOf(r)?.image_url) {
          try {
            image_url = await imagesApi.upload(await emojiFile(emoji, r.nom));
          } catch {
            image_url = null;
          }
        }
        const price = String(r.prix).trim() === "" ? null : Number(String(r.prix).replace(",", "."));
        return {
          nom: r.nom.trim(),
          prix: price,
          stock: String(r.stock).trim() === "" ? 0 : Number(r.stock),
          image_url,
        };
      })
    );
    const { data } = await voiceApi.applyProducts({ event_id: props.eventId, produits });
    emit("done", { added: data.ajoutes, updated: data.mis_a_jour, noPrice: data.sans_prix || [] });
    rows.value = [];
    close();
  } catch (e) {
    saveError.value = e?.response?.data?.detail || "Enregistrement impossible : rien n'a été ajouté, réessayez.";
  } finally {
    busy.value = false;
  }
}

function close() {
  voice.cancel();
  emit("update:modelValue", false);
}

// À l'ouverture : on vérifie la configuration puis on écoute tout de suite.
watch(
  () => props.modelValue,
  async (open) => {
    if (!open) return;
    rows.value = [];
    transcription.value = "";
    typed.value = "";
    saveError.value = "";
    voice.error.value = "";
    try {
      const { data } = await voiceApi.status();
      notConfigured.value = !data.configured;
    } catch {
      notConfigured.value = false;
    }
    if (!notConfigured.value) voice.listen();
  }
);
</script>

<style scoped>
.vtitle { font-size: 1rem; font-weight: 700; padding: 1rem 1.25rem 0; display: flex; align-items: center; gap: 0.5rem; }
.vactions { padding: 0 1.25rem 1rem; gap: 0.5rem; flex-wrap: wrap; }
.vactions button { display: flex; align-items: center; gap: 0.35rem; }
.heard { font-style: italic; color: #444; margin: 0 0 0.75rem; }
.ms { color: #999; font-style: normal; font-size: 0.85rem; }
.preview { width: 100%; }
.preview th, .preview td { padding-left: 0.35rem; padding-right: 0.35rem; }
.preview input { width: 100%; min-width: 60px; }
.cell { display: flex; align-items: center; gap: 0.35rem; }
.ask {
  flex: none; width: 20px; height: 20px; border-radius: 50%; background: #f5b800; color: #000;
  font-weight: 800; font-size: 0.8rem; display: inline-flex; align-items: center; justify-content: center; cursor: help;
}
.legend { font-size: 0.85rem; color: #666; display: flex; align-items: center; gap: 0.4rem; margin: 0.5rem 0; }
.exists { color: #1c7ed6; display: block; margin-top: 0.2rem; }
.row-error { color: #c92a2a; display: block; margin-top: 0.2rem; }
.no-price { color: #8a6d00; display: block; margin-top: 0.2rem; }
.img-cell { width: 52px; position: relative; }
.thumb {
  width: 42px; height: 42px; padding: 0; border: 1px dashed #ccc; border-radius: 8px; background: #fafafa;
  cursor: pointer; display: flex; align-items: center; justify-content: center; overflow: hidden;
}
.thumb img { width: 100%; height: 100%; display: block; }
.emoji-input { width: 70px !important; min-width: 0 !important; margin-top: 0.3rem; text-align: center; font-size: 1.1rem; }
.icon-btn { background: none; border: none; cursor: pointer; color: #888; padding: 0.25rem; }
.link-btn { background: none; border: none; color: #5f3dc4; cursor: pointer; display: flex; align-items: center; gap: 0.25rem; padding: 0.25rem 0; font-weight: 600; }
.text-mode { display: flex; gap: 0.5rem; margin-top: 1rem; }
.text-mode input { flex: 1; }
</style>
