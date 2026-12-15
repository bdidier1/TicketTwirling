<template>
  <v-dialog :model-value="modelValue" max-width="680" persistent @update:model-value="close">
    <v-card class="voice-card voice-card--cart">
      <div class="voice-head voice-head--cart">
        <div class="voice-head-icon"><v-icon size="26" color="white">mdi-cart-plus</v-icon></div>
        <div class="voice-head-text">
          <div class="voice-head-title">Panier en vocal <span class="beta-badge beta-badge--light">bêta</span></div>
          <div class="voice-head-sub">Ce que vous dites est mis dans le <strong>panier du client</strong>, pour la vente en cours.</div>
        </div>
      </div>

      <v-card-text class="pa-4">
        <div v-if="notConfigured" class="danger-banner">
          La saisie vocale n'est pas configurée : un administrateur doit enregistrer une clé Gemini dans
          <RouterLink to="/settings" @click="close">Paramètres</RouterLink>.
        </div>

        <VoiceListening
          v-if="voice.phase.value !== 'idle'"
          mode="cart"
          :phase="voice.phase.value"
          :level="voice.level.value"
          :elapsed="voice.elapsed.value"
          :seconds="voice.seconds.value"
          hint="Exemple : « 2 Coca, 1 Fanta et 3 crêpes », « un café offert »"
          @finish="voice.finish"
          @cancel="voice.cancel"
        />

        <template v-else>
          <div v-if="voice.error.value" class="danger-banner">{{ voice.error.value }}</div>
          <p v-if="transcription" class="heard">« {{ transcription }} »<span v-if="ms" class="ms"> · {{ (ms / 1000).toFixed(1) }} s</span></p>

          <div v-if="rows.length" class="table-scroll">
            <table class="table-card preview">
              <thead>
                <tr><th>Produit</th><th>Qté</th><th>Offert</th><th>Sous-total</th><th></th></tr>
              </thead>
              <tbody>
                <tr v-for="(row, i) in rows" :key="row.key">
                  <td data-label="Produit">
                    <div class="cell">
                      <select v-model="row.productId" @change="row.flags.product = ''">
                        <option :value="null">Choisir un produit</option>
                        <option v-for="p in products" :key="p.id" :value="p.id">
                          {{ p.name }} ({{ Number(p.price).toFixed(2) }} €, {{ p.stock_quantity }} en stock)
                        </option>
                      </select>
                      <span v-if="row.flags.product" class="ask" :title="row.flags.product">?</span>
                    </div>
                    <small v-if="row.flags.product" class="note">{{ row.flags.product }}</small>
                    <small v-if="stockProblem(row)" class="row-error">{{ stockProblem(row) }}</small>
                  </td>
                  <td data-label="Qté">
                    <div class="cell">
                      <input v-model.number="row.quantity" type="number" min="1" step="1" inputmode="numeric" class="qty" @input="row.flags.quantity = ''" />
                      <span v-if="row.flags.quantity" class="ask" :title="row.flags.quantity">?</span>
                    </div>
                  </td>
                  <td data-label="Offert"><input v-model="row.free" type="checkbox" /></td>
                  <td data-label="Sous-total">{{ subtotal(row) }}</td>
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
            <span class="ask">?</span> information non dite ou mal comprise : à vérifier. Corrigez à la main ou redites.
          </p>

          <div class="text-mode">
            <input v-model="typed" placeholder="Ou écrivez la commande ici…" @keydown.enter="analyseText" />
            <button class="secondary" :disabled="!typed.trim() || busy" @click="analyseText">Analyser</button>
          </div>
          <div v-if="addError" class="danger-banner" style="margin-top:0.75rem">{{ addError }}</div>
        </template>
      </v-card-text>

      <v-card-actions v-if="voice.phase.value === 'idle'" class="vactions">
        <button class="secondary" @click="close">Annuler</button>
        <span style="flex:1" />
        <button class="secondary" :disabled="busy || notConfigured" @click="voice.listen">
          <v-icon size="16">mdi-microphone</v-icon> {{ rows.length ? 'Redire' : 'Parler' }}
        </button>
        <button class="btn-success" :disabled="!rows.length || busy" @click="confirm">
          <v-icon size="16">mdi-cart-plus</v-icon> Ajouter au panier
        </button>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup>
import { computed, ref, watch } from "vue";
import { RouterLink } from "vue-router";
import { voiceApi } from "../api/voice";
import { useVoiceCapture } from "../utils/useVoiceCapture";
import VoiceListening from "./VoiceListening.vue";

const props = defineProps({
  modelValue: { type: Boolean, default: false },
  eventId: { type: Number, default: null },
  products: { type: Array, default: () => [] },
  // Quantité déjà dans le panier pour un produit (toutes lignes).
  inCart: { type: Function, default: () => 0 },
});
const emit = defineEmits(["update:modelValue", "add"]);

const rows = ref([]);
const transcription = ref("");
const ms = ref(0);
const typed = ref("");
const busy = ref(false);
const addError = ref("");
const notConfigured = ref(false);
let keySeq = 0;

const voice = useVoiceCapture((audio) => analyse({ audio, mime: "audio/wav" }));
const byId = computed(() => Object.fromEntries(props.products.map((p) => [p.id, p])));
const hasFlags = computed(() => rows.value.some((r) => r.flags.product || r.flags.quantity));

function toRow(a) {
  return {
    key: ++keySeq,
    productId: a.produit_id ?? null,
    quantity: a.quantite ?? 1,
    free: !!a.offert,
    flags: {
      product: a.produit_id == null
        ? `« ${a.entendu} » n'est pas sur la carte : choisissez le produit`
        : a.incertain ? `Compris « ${a.entendu} » : à vérifier` : "",
      quantity: a.quantite == null ? "Quantité non dite : 1 par défaut" : "",
    },
  };
}

function subtotal(row) {
  const p = byId.value[row.productId];
  if (!p || row.free) return row.free && p ? "Offert" : "";
  return (Number(p.price) * (Number(row.quantity) || 0)).toFixed(2) + " €";
}

// Stock restant pour ce produit, compte tenu du panier et des autres lignes.
function stockProblem(row) {
  const p = byId.value[row.productId];
  if (!p) return "";
  const asked = rows.value.filter((r) => r.productId === row.productId).reduce((s, r) => s + (Number(r.quantity) || 0), 0);
  const left = p.stock_quantity - props.inCart(p.id);
  return asked > left ? `Stock insuffisant : ${Math.max(0, left)} disponible(s).` : "";
}

async function analyse(input) {
  addError.value = "";
  const { data } = await voiceApi.cart({ ...input, event_id: props.eventId });
  transcription.value = data.transcription || "";
  ms.value = data.ms || 0;
  rows.value = (data.articles || []).map(toRow);
  if (!rows.value.length) voice.error.value = "Aucun produit compris. Réessayez : « 2 Coca et 1 crêpe ».";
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

function confirm() {
  addError.value = "";
  if (rows.value.some((r) => !r.productId)) {
    addError.value = "Choisissez un produit pour chaque ligne (ou retirez la ligne).";
    return;
  }
  if (rows.value.some((r) => !(Number(r.quantity) >= 1) || !Number.isInteger(Number(r.quantity)))) {
    addError.value = "Chaque quantité doit être un nombre entier, au moins 1.";
    return;
  }
  if (rows.value.some((r) => stockProblem(r))) {
    addError.value = "Stock insuffisant pour au moins un produit : réduisez la quantité.";
    return;
  }
  emit("add", rows.value.map((r) => ({ product: byId.value[r.productId], quantity: Number(r.quantity), free: r.free })));
  close();
}

function close() {
  voice.cancel();
  emit("update:modelValue", false);
}

watch(
  () => props.modelValue,
  async (open) => {
    if (!open) return;
    rows.value = [];
    transcription.value = "";
    typed.value = "";
    addError.value = "";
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
.preview select { width: 100%; min-width: 0; max-width: 300px; }
.qty { width: 64px; min-width: 0; }
.cell { display: flex; align-items: center; gap: 0.35rem; }
.ask {
  flex: none; width: 20px; height: 20px; border-radius: 50%; background: #f5b800; color: #000;
  font-weight: 800; font-size: 0.8rem; display: inline-flex; align-items: center; justify-content: center; cursor: help;
}
.note { color: #8a6d00; display: block; margin-top: 0.2rem; }
.legend { font-size: 0.85rem; color: #666; display: flex; align-items: center; gap: 0.4rem; margin: 0.5rem 0; }
.row-error { color: #c92a2a; display: block; margin-top: 0.2rem; }
.icon-btn { background: none; border: none; cursor: pointer; color: #888; padding: 0.25rem; }
.text-mode { display: flex; gap: 0.5rem; margin-top: 1rem; }
.text-mode input { flex: 1; }
</style>
