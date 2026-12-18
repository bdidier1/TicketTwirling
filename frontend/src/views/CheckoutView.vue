<template>
  <div ref="pageEl" class="checkout-page" :class="{ 'is-fixed': pageHeight }" :style="pageHeight ? { height: pageHeight + 'px' } : null">
  <!-- ── En-tête ─────────────────────────────────────────────────────────── -->
  <section class="panel" style="margin-bottom: 1rem">
    <div class="top-actions">
      <h2 style="margin: 0; display: flex; align-items: center; gap: 0.5rem; flex-wrap: wrap">
        <v-icon size="24">mdi-cash-register</v-icon>
        Caisse
        <span v-if="currentEvent" class="event-badge">
          <v-icon size="14">mdi-calendar-star</v-icon> {{ currentEvent.name }}
        </span>
      </h2>
      <RouterLink to="/orders">
        <button class="secondary" style="display: flex; align-items: center; gap: 0.4rem">
          <v-icon size="16">mdi-history</v-icon>
          Toutes les commandes
        </button>
      </RouterLink>
    </div>
  </section>

  <!-- ── Aucun événement sélectionné ─────────────────────────────────────── -->
  <div v-if="!currentEvent" class="danger-banner" style="margin-bottom: 1rem">
    <v-icon color="error" size="20">mdi-calendar-alert</v-icon>
    Aucun événement sélectionné. Choisissez-en un dans la barre de navigation, ou créez-en un dans
    <RouterLink to="/settings#events" style="color:#8e0018;font-weight:700;margin-left:4px">Paramètres → Événements</RouterLink>.
  </div>


  <!-- ── Bannière d'erreur de stock ─────────────────────────────────────── -->
  <div v-if="stockError" class="danger-banner" style="display: flex; align-items: center; gap: 0.5rem; margin-bottom: 1rem">
    <v-icon color="error" size="20">mdi-alert-circle</v-icon>
    {{ stockError }}
  </div>
  <div v-if="voiceNotice" class="voice-notice">
    <v-icon color="success" size="20">mdi-check-circle</v-icon>
    {{ voiceNotice }}
  </div>

  <!-- ── Grille principale : produits + panier ───────────────────────────── -->
  <div class="grid-2">

    <!-- ── Produits disponibles ──────────────────────────────────────────── -->
    <section class="panel products-panel">
      <div class="top-actions" style="margin-bottom: 0.85rem">
        <h2 style="display: flex; align-items: center; gap: 0.5rem; margin: 0">
          <v-icon size="22">mdi-package-variant</v-icon>
          Produits disponibles
        </h2>
        <div style="display:flex;gap:0.5rem;flex-wrap:wrap">
          <button
            v-if="canVoice && opt('voice')"
            class="secondary voice-btn voice-btn--products"
            :disabled="!eventStore.currentEventId"
            title="Créer de nouveaux produits en les dictant (nom, prix, stock) : aperçu avant de créer"
            @click="voiceProductsOpen = true"
          >
            <v-icon size="16">mdi-package-variant-plus</v-icon>
            Créer en vocal
            <span class="beta-badge">bêta</span>
          </button>
          <button class="btn-success" style="display:flex;align-items:center;gap:0.4rem" @click="openNewProduct">
            <v-icon size="16">mdi-plus</v-icon>
            Nouveau produit
          </button>
        </div>
      </div>

      <!-- Barre de recherche -->
      <div style="margin-bottom: 1rem; position: relative">
        <v-icon
          size="18"
          style="position: absolute; left: 0.65rem; top: 50%; transform: translateY(-50%); color: #888; pointer-events: none"
        >
          mdi-magnify
        </v-icon>
        <input
          v-model="searchQuery"
          placeholder="Rechercher un produit…"
          style="padding-left: 2.2rem"
        />
        <small v-if="searchQuery && filteredProducts.length === 0" style="color: #888; margin-top: 0.3rem; display: block">
          Aucun produit ne correspond à « {{ searchQuery }} »
        </small>
      </div>

      <!-- Liste produits (lignes adaptées à tous les écrans) -->
      <div class="product-list">
        <div
          v-for="product in filteredProducts"
          :key="product.id"
          :class="['product-row', { 'product-row--low': stockLevel(product) === 'low', 'product-row--out': stockLevel(product) === 'out' }]"
        >
          <img
            v-if="product.image_url"
            :src="resolveImageUrl(product.image_url)"
            :alt="product.name"
            class="product-thumb"
          />
          <div v-else class="product-thumb-placeholder">
            <v-icon size="20" style="color:#ccc">mdi-image-off</v-icon>
          </div>

          <div class="product-info">
            <div class="product-name">{{ product.name }}</div>
            <div class="product-meta">
              <span class="product-price">{{ toCurrency(product.price) }}</span>
              <span v-if="stockLevel(product) === 'out'" class="stock-alert stock-alert--out">
                <v-icon size="13">mdi-close-octagon</v-icon> Épuisé
              </span>
              <span v-else-if="stockLevel(product) === 'low'" class="stock-alert stock-alert--low" title="Stock bas : pensez à réapprovisionner">
                <v-icon size="13">mdi-alert</v-icon> Plus que {{ product.stock_quantity }}
              </span>
              <span v-else class="product-stock" style="color:#2f9e44">
                <v-icon size="13">mdi-package-variant</v-icon> {{ product.stock_quantity }} en stock
              </span>
              <span v-if="product.has_deposit" class="deposit-tag">
                <v-icon size="12">mdi-cup</v-icon> Consigne
              </span>
            </div>
          </div>

          <div class="product-row-actions">
            <button
              class="btn-success add-btn"
              :disabled="product.stock_quantity <= 0"
              @click="addToCartWithStockCheck(product)"
            >
              <v-icon size="20">mdi-cart-plus</v-icon>
              Ajouter
            </button>
            <button
              v-if="opt('offer')"
              class="btn-gift add-btn"
              :disabled="product.stock_quantity <= 0"
              title="Offrir (0 €, décompté du stock)"
              @click="giftProduct(product)"
            >
              <v-icon size="20">mdi-gift</v-icon>
              Offrir
            </button>
            <div class="mini-actions">
              <button class="btn-warning mini-btn" title="Modifier" @click="startEditProduct(product)">
                <v-icon size="16">mdi-pencil</v-icon>
              </button>
              <button class="btn-danger mini-btn" title="Supprimer" @click="promptDeleteProduct(product)">
                <v-icon size="16">mdi-trash-can</v-icon>
              </button>
            </div>
          </div>
        </div>

        <p v-if="filteredProducts.length === 0 && !searchQuery" style="text-align:center;color:#888;padding:1.5rem">
          Aucun produit disponible
        </p>
      </div>
    </section>

    <!-- ── Panier (suit le défilement sur grand écran) ────────────────────── -->
    <div class="cart-col">
      <CartPanel
        :items="store.cart"
        :total="store.cartTotal"
        :busy="busy"
        @remove="store.removeLine"
        @change-qty="onChangeQty"
        :voice="canVoice && opt('voice') && !!eventStore.currentEventId"
        :payments="opt('payments')"
        :cash-change="opt('cash_change')"
        @checkout="checkout"
        @voice="voiceCartOpen = true"
      />

      <!-- ── Commande validée ────────────────────────────────────────────────── -->
      <section v-if="lastSaleId" class="panel" style="margin-top: 1rem; border-left: 4px solid #2f9e44">
        <h3 style="display: flex; align-items: center; gap: 0.5rem; margin-top: 0; color: #2f9e44">
          <v-icon color="success" size="22">mdi-check-circle</v-icon>
          Commande validée
        </h3>
        <p style="margin: 0 0 1rem; color: #444">
          Numéro de ticket : <strong>#{{ lastSaleId }}</strong>
          <span v-if="savedPrintMode === 'per-product'" style="margin-left:0.5rem;font-size:0.85rem;color:#666">
            ({{ savedCartSnapshot.length }} tickets séparés)
          </span>
        </p>

        <!-- Aperçu visuel du/des ticket(s) -->
        <div v-if="previewSections.length" class="ticket-previews">
          <p class="preview-label">
            <v-icon size="15">mdi-eye-outline</v-icon>
            Aperçu : exactement ce qui sera imprimé
          </p>
          <div class="previews-grid">
            <div v-for="(html, i) in previewSections" :key="i" class="preview-item">
              <span v-if="previewSections.length > 1" class="preview-num">
                Ticket {{ i + 1 }} / {{ previewSections.length }}
              </span>
              <TicketPreview :html="html" />
            </div>
          </div>
        </div>

        <!-- Statut d'impression -->
        <div v-if="printStatus" class="print-status" :class="`ps-${printStatus.status}`">
          <v-icon size="18">{{ printStatusIcon }}</v-icon>
          <div>
            <strong>{{ printStatusLabel }}</strong>
            <div style="font-size:0.85rem">{{ printStatus.message }}</div>
            <div v-if="printStatus.queued_jobs > 0" style="font-size:0.82rem;margin-top:2px">
              {{ printStatus.queued_jobs }} ticket(s) en file d'attente sur l'imprimante.
            </div>
          </div>
        </div>

        <div style="display: flex; align-items: center; gap: 0.75rem; flex-wrap: wrap">
          <button
            class="btn-success"
            style="display: flex; align-items: center; gap: 0.4rem"
            :disabled="printing"
            @click="printTicket"
          >
            <v-icon size="16">{{ printing ? 'mdi-loading mdi-spin' : 'mdi-printer' }}</v-icon>
            {{ printing ? 'Impression…' : (isPrinted ? 'Réimprimer' : 'Imprimer') }}
          </button>
          <button
            class="secondary"
            style="display: flex; align-items: center; gap: 0.4rem"
            @click="showPrintHelp = !showPrintHelp"
          >
            <v-icon size="16">mdi-help-circle-outline</v-icon>
            Ticket non imprimé ?
          </button>
          <button
            class="secondary"
            style="display: flex; align-items: center; gap: 0.4rem"
            @click="nextOrder"
          >
            <v-icon size="16">mdi-cart-plus</v-icon>
            Nouvelle commande
          </button>
        </div>

        <!-- Aide / diagnostic d'impression -->
        <div v-if="showPrintHelp" class="print-help">
          <p style="font-weight:700;margin:0 0 0.4rem;display:flex;align-items:center;gap:0.4rem">
            <v-icon size="16">{{ printStatusIcon }}</v-icon> État de l'impression : {{ printStatusLabel || 'aucune impression lancée' }}
          </p>
          <p v-if="printStatus" style="margin:0 0 0.4rem">{{ printStatus.message }}</p>
          <ul style="margin:0 0 0.5rem;padding-left:1.2rem;font-size:0.9rem;color:#444">
            <li v-if="printStatus && printStatus.queued_jobs > 0">
              <strong>{{ printStatus.queued_jobs }} ticket(s) en file d'attente</strong> : l'imprimante est occupée, hors ligne, ou en panne de papier. Vérifiez-la.
            </li>
            <li v-if="!printStatus || printStatus.status === 'error'">
              Vérifiez que l'imprimante est <strong>allumée</strong> et bien <strong>sélectionnée</strong> dans Paramètres → Configuration.
            </li>
            <li>Vous pouvez cliquer sur <strong>« Réimprimer »</strong> pour renvoyer le ticket.</li>
          </ul>
          <RouterLink to="/settings">
            <button class="secondary" style="display:flex;align-items:center;gap:0.35rem;font-size:0.85rem">
              <v-icon size="14">mdi-cog</v-icon> Ouvrir les paramètres d'imprimante
            </button>
          </RouterLink>
        </div>

        <small v-if="message" style="display: block; margin-top: 0.75rem; color: #444">
          {{ message }}
        </small>
      </section>
    </div>
  </div>

  <!-- ── Saisie vocale (bêta) ────────────────────────────────────────────── -->
  <VoiceProductsDialog
    v-model="voiceProductsOpen"
    :event-id="eventStore.currentEventId"
    :products="products"
    @done="onVoiceProductsDone"
  />
  <VoiceCartDialog
    v-model="voiceCartOpen"
    :event-id="eventStore.currentEventId"
    :products="products.filter((p) => p.is_active !== false)"
    :in-cart="(id) => requestedQtyFor(id)"
    @add="onVoiceCartAdd"
  />


  <small v-if="errorMessage" class="error" style="display: block; margin-top: 0.5rem">
    {{ errorMessage }}
  </small>

  <!-- ── Dialog : ajout / modification produit ──────────────────────────── -->
  <v-dialog v-model="productDialog" max-width="520" persistent>
    <v-card>
      <v-card-title style="font-size:1rem;font-weight:700;padding:1rem 1.25rem 0;display:flex;align-items:center;gap:0.5rem">
        <v-icon size="20">{{ editingProduct ? 'mdi-pencil' : 'mdi-plus-circle' }}</v-icon>
        {{ editingProduct ? 'Modifier le produit' : 'Nouveau produit' }}
      </v-card-title>
      <v-card-text class="pa-4">
        <ProductForm
          :key="productFormKey"
          :mode="editingProduct ? 'update' : 'create'"
          :initial-value="editingProduct || defaultForm"
          :error-message="productErrorMessage"
          @submit="onProductSubmit"
          @cancel="closeProductDialog"
        />
      </v-card-text>
    </v-card>
  </v-dialog>

  <!-- ── Dialog : information consigne ──────────────────────────────────── -->
  <v-dialog v-model="depositDialog" max-width="440">
    <v-card class="pa-1">
      <v-card-title style="font-size:1.05rem;font-weight:700;padding:1rem 1.25rem 0.5rem;display:flex;align-items:center;gap:0.5rem;color:#8a6800">
        <v-icon color="#c89500" size="24">mdi-cup</v-icon>
        Ce produit a une consigne
      </v-card-title>
      <v-card-text style="color:#444;padding:0 1.25rem 0.5rem;font-size:1rem">
        <strong>« {{ depositProductName }} »</strong> est un produit consigné.
        <br />
        Pensez à <strong>informer le client</strong> qu'une consigne s'applique.
      </v-card-text>
      <v-card-actions style="padding:0.5rem 1.25rem 1rem;justify-content:flex-end">
        <button class="btn-success" style="display:flex;align-items:center;gap:0.35rem" @click="depositDialog = false">
          <v-icon size="16">mdi-check</v-icon>
          J'ai informé le client
        </button>
      </v-card-actions>
    </v-card>
  </v-dialog>

  <!-- ── Dialog : confirmation suppression produit ──────────────────────── -->
  <v-dialog v-model="deleteProductDialog" max-width="420">
    <v-card class="pa-1">
      <v-card-title style="font-size:1rem;font-weight:700;padding:1rem 1.25rem 0.5rem;display:flex;align-items:center;gap:0.5rem;color:#b00020">
        <v-icon color="error" size="22">mdi-alert-circle</v-icon>
        Supprimer « {{ deletingProduct?.name }} » ?
      </v-card-title>
      <v-card-text style="color:#444;padding:0 1.25rem 0.5rem">
        Ce produit sera définitivement supprimé du catalogue. Cette action est irréversible.
      </v-card-text>
      <v-card-actions style="padding:0.5rem 1.25rem 1rem;justify-content:flex-end;gap:0.5rem">
        <button class="secondary" @click="deleteProductDialog = false">Annuler</button>
        <button class="btn-danger" style="display:flex;align-items:center;gap:0.35rem" @click="confirmDeleteProduct">
          <v-icon size="14">mdi-trash-can</v-icon>
          Supprimer
        </button>
      </v-card-actions>
    </v-card>
  </v-dialog>
  </div>
</template>

<script setup>
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { RouterLink } from "vue-router";

import CartPanel from "../components/CartPanel.vue";
import ProductForm from "../components/ProductForm.vue";
import TicketPreview from "../components/TicketPreview.vue";
import VoiceProductsDialog from "../components/VoiceProductsDialog.vue";
import VoiceCartDialog from "../components/VoiceCartDialog.vue";
import { voiceSupported } from "../utils/voiceRecorder";
import { onLiveChange } from "../utils/liveSync";
import { productsApi } from "../api/products";
import { salesApi } from "../api/sales";
import { printerApi } from "../api/printer";
import { usePosStore, lineKeyOf } from "../stores/posStore";
import { useEventStore } from "../stores/eventStore";
import { usePrinterStore } from "../stores/printerStore";
import {
  printThermalTicket,
  printPerProductTickets,
  getGlobalSections,
  getPerProductSections,
  setTicketHeader,
} from "../utils/ticketPrinter";
import { resolveImageUrl } from "../utils/resolveUrl";
import { eventOption, ticketLayout } from "../utils/eventOptions";
import { toCurrency } from "../utils/currency";

const store = usePosStore();
const eventStore = useEventStore();
const printerStore = usePrinterStore();
const currentEvent = computed(() => eventStore.currentEvent);

/* ─── Produits ─────────────────────────────────────────────────────────── */
const products = ref([]);
const searchQuery = ref("");
const productDialog = ref(false);
const productFormKey = ref(0);
const editingProduct = ref(null);
const deletingProduct = ref(null);
const deleteProductDialog = ref(false);
const productErrorMessage = ref("");

const defaultForm = { name: "", image_url: "", price: 1, stock_quantity: 0 };

const filteredProducts = computed(() => {
  const q = searchQuery.value.trim().toLowerCase();
  const list = products.value.filter((p) => p.is_active !== false);
  if (!q) return list;
  return list.filter((p) => p.name.toLowerCase().includes(q));
});

// Fonctions activées pour l'événement (Paramètres, Événements).
const opt = (key) => eventOption(eventStore.currentEvent, key);

const productMap = computed(() =>
  Object.fromEntries(products.value.map((p) => [p.id, p]))
);

// Alerte de stock : seuil réglé sur l'événement (Paramètres, Événements).
function stockLevel(product) {
  if (product.stock_quantity <= 0) return "out";
  if (!opt("low_stock")) return "ok";
  const threshold = eventStore.currentEvent?.low_stock_threshold ?? 5;
  return product.stock_quantity <= threshold ? "low" : "ok";
}

async function loadProducts() {
  if (!eventStore.currentEventId) {
    products.value = [];
    return;
  }
  const { data } = await productsApi.list(eventStore.currentEventId);
  products.value = data;
  // Retire du panier les produits qui ne sont plus disponibles (supprimés ici
  // ou depuis un autre appareil).
  store.pruneCart(data.map((p) => p.id));
}

// Stock et produits modifiés depuis un autre PC : mis à jour sans recharger la page.
onLiveChange(loadProducts);

function openNewProduct() {
  editingProduct.value = null;
  productErrorMessage.value = "";
  productFormKey.value++;
  productDialog.value = true;
}

function startEditProduct(product) {
  editingProduct.value = { ...product };
  productErrorMessage.value = "";
  productFormKey.value++;
  productDialog.value = true;
}

function closeProductDialog() {
  productDialog.value = false;
  editingProduct.value = null;
  productErrorMessage.value = "";
}

function promptDeleteProduct(product) {
  deletingProduct.value = product;
  deleteProductDialog.value = true;
}

async function onProductSubmit(form) {
  productErrorMessage.value = "";
  try {
    if (editingProduct.value) {
      await productsApi.update(editingProduct.value.id, form);
    } else {
      await productsApi.create({ ...form, event_id: eventStore.currentEventId });
    }
    await loadProducts();
    closeProductDialog();
  } catch (error) {
    productErrorMessage.value = error?.response?.data?.detail || "Erreur lors de l'enregistrement.";
  }
}

async function confirmDeleteProduct() {
  if (!deletingProduct.value) return;
  const deletedId = deletingProduct.value.id;
  try {
    await productsApi.remove(deletedId);
    // Le produit supprimé ne doit plus figurer dans le panier.
    store.removeFromCart(deletedId);
    await loadProducts();
  } catch (error) {
    errorMessage.value = error?.response?.data?.detail || "Suppression impossible.";
  } finally {
    deleteProductDialog.value = false;
    deletingProduct.value = null;
  }
}

/* ─── Panier ────────────────────────────────────────────────────────────── */
const busy = ref(false);
const errorMessage = ref("");
const stockError = ref("");

// Popup « consigne » affiché à la première mise au panier d'un produit consigné.
const depositDialog = ref(false);
const depositProductName = ref("");

// Quantité déjà demandée pour un produit, toutes lignes confondues (payante +
// offerte), en excluant éventuellement une ligne (celle qu'on est en train de
// modifier).
function requestedQtyFor(productId, exceptLineKey = null) {
  return store.cart
    .filter((row) => row.productId === productId && lineKeyOf(row) !== exceptLineKey)
    .reduce((sum, row) => sum + Number(row.quantity || 0), 0);
}

// Ajoute une unité (payante ou offerte) en vérifiant le stock global du produit.
function tryAdd(product, free) {
  stockError.value = "";
  if (requestedQtyFor(product.id) + 1 > product.stock_quantity) {
    stockError.value = `Impossible : quantité demandée pour « ${product.name} » supérieure au stock (${product.stock_quantity}).`;
    return;
  }
  // Le produit entre-t-il dans le panier (pas encore présent) ?
  const wasAbsent = requestedQtyFor(product.id) === 0;
  store.addToCart(product, { free });
  // Consigne : on avertit le vendeur une fois, à la première mise au panier.
  if (product.has_deposit && wasAbsent) {
    depositProductName.value = product.name;
    depositDialog.value = true;
  }
}

/* ─── Saisie vocale (bêta) ──────────────────────────────────────────────── */
// Le micro n'est disponible que dans la fenêtre de l'appli ou en https
// (pas sur un téléphone connecté en http).
const canVoice = window.isSecureContext && voiceSupported();
const voiceProductsOpen = ref(false);
const voiceCartOpen = ref(false);

async function onVoiceProductsDone({ added, updated, noPrice = [] }) {
  await loadProducts();
  const parts = [];
  if (added) parts.push(`${added} produit(s) ajouté(s)`);
  if (updated) parts.push(`${updated} mis à jour`);
  let text = parts.join(", ") + ".";
  if (noPrice.length) text += ` Sans prix (0 €, à compléter) : ${noPrice.join(", ")}.`;
  voiceNotice.value = text;
  setTimeout(() => { voiceNotice.value = ""; }, noPrice.length ? 9000 : 4000);
}
const voiceNotice = ref("");

// Lignes validées dans l'aperçu : même chemin qu'un clic (stock, consigne).
function onVoiceCartAdd(lines) {
  for (const { product, quantity, free } of lines) {
    const fresh = productMap.value[product.id] || product;
    for (let i = 0; i < quantity; i++) {
      tryAdd(fresh, free);
      if (stockError.value) return;
    }
  }
}

function addToCartWithStockCheck(product) {
  tryAdd(product, false);
}

// Bouton « Offrir » : ajoute le produit à 0 € (décompté du stock).
function giftProduct(product) {
  tryAdd(product, true);
}

function onChangeQty(lineKey, quantity) {
  stockError.value = "";
  const row = store.cart.find((r) => lineKeyOf(r) === lineKey);
  if (!row) return;
  const product = productMap.value[row.productId];
  if (!product) return;
  // Stock disponible pour cette ligne = stock total - ce que réclament les
  // autres lignes du même produit.
  const otherLines = requestedQtyFor(product.id, lineKey);
  const maxForThisLine = product.stock_quantity - otherLines;
  if (quantity > maxForThisLine) {
    stockError.value = `Quantité trop élevée : « ${product.name} » n'a que ${product.stock_quantity} en stock.`;
    store.changeQuantity(lineKey, Math.max(1, maxForThisLine));
    return;
  }
  store.changeQuantity(lineKey, quantity);
}

// Applique l'en-tête de ticket personnalisé de l'événement courant.
function applyTicketHeader() {
  const ev = currentEvent.value;
  setTicketHeader(ticketLayout(ev));
}

// Change d'événement : chaque événement a son propre panier (on ne le vide pas).
watch(
  () => eventStore.currentEventId,
  async () => {
    lastSaleId.value = null;
    previewSections.value = [];
    printStatus.value = null;
    applyTicketHeader();
    await loadProducts();
  }
);

/* ─── Checkout + impression ─────────────────────────────────────────────── */
const message = ref("");
const lastSaleId = ref(null);
const isPrinted = ref(false);
const savedPrintMode = ref("global");
const savedCartSnapshot = ref([]);
const previewSections = ref([]); // HTML de chaque ticket, pour l'aperçu à l'écran
const printStatus = ref(null); // { status, confirmed, queued_jobs, message }
const printing = ref(false);
const showPrintHelp = ref(false);
let lastTicketData = null; // payload du ticket, mémorisé pour éviter un double appel

async function checkout(printMode, paymentMethod) {
  if (!eventStore.currentEventId) {
    errorMessage.value = "Sélectionnez ou créez un événement avant de vendre.";
    return;
  }

  busy.value = true;
  errorMessage.value = "";
  stockError.value = "";
  message.value = "";
  previewSections.value = [];
  printStatus.value = null;
  lastTicketData = null;

  savedPrintMode.value = printMode ?? "global";
  savedCartSnapshot.value = store.cart.map((item) => ({ ...item }));
  applyTicketHeader();

  try {
    const payload = {
      event_id: eventStore.currentEventId,
      items: store.cart.map((item) => ({
        product_id: item.productId,
        quantity: item.quantity,
        free: !!item.free,
      })),
      payment_method: paymentMethod || null,
    };
    const { data } = await salesApi.checkout(payload);
    lastSaleId.value = data.id;
    isPrinted.value = false;
    store.clearCart();
    await loadProducts();

    // Génère l'aperçu visuel du/des ticket(s).
    await buildPreview();

    // Impression automatique dès que la commande est validée (si activée).
    if (printerStore.autoPrint) {
      await printTicket();
    } else {
      message.value = "Aperçu du ticket ci-dessous. Cliquez sur « Imprimer ».";
    }
  } catch (error) {
    errorMessage.value = error?.response?.data?.detail || "Erreur pendant la validation.";
  } finally {
    busy.value = false;
  }
}

function ticketDateStr() {
  return (
    lastTicketData?.raw_text
      ?.split("\n")
      .find((l) => l.startsWith("Date:"))
      ?.replace("Date:", "")
      .trim() || new Date().toLocaleString("fr-FR", { timeZone: "Europe/Paris" })
  );
}

async function buildPreview() {
  if (!lastSaleId.value) return;
  try {
    const { data: ticketData } = await printerApi.ticket(lastSaleId.value);
    lastTicketData = ticketData;

    if (savedPrintMode.value === "per-product" && savedCartSnapshot.value.length >= 1) {
      previewSections.value = getPerProductSections(savedCartSnapshot.value, lastSaleId.value, ticketDateStr());
    } else {
      previewSections.value = getGlobalSections(ticketData);
    }
  } catch (error) {
    previewSections.value = [];
    errorMessage.value = error?.response?.data?.detail || "Impossible de générer l'aperçu du ticket.";
  }
}

async function printTicket() {
  if (!lastSaleId.value || printing.value) return;
  printing.value = true;
  printStatus.value = null;
  message.value = "";

  const printerName = printerStore.printerName;
  const backendMode = savedPrintMode.value === "per-product" ? "per-product" : "single";

  try {
    if (printerName) {
      // Impression directe côté serveur (sans boîte de dialogue).
      const { data } = await printerApi.printSale(lastSaleId.value, printerName, backendMode);
      printStatus.value = data;
      isPrinted.value = data.confirmed;
    } else {
      // Pas d'imprimante configurée : repli sur l'impression navigateur.
      if (savedPrintMode.value === "per-product" && savedCartSnapshot.value.length >= 1) {
        await printPerProductTickets(savedCartSnapshot.value, lastSaleId.value, ticketDateStr());
      } else {
        await printThermalTicket(lastTicketData);
      }
      printStatus.value = {
        status: "browser",
        confirmed: true,
        queued_jobs: 0,
        message: "Envoyé via le navigateur (aucune imprimante sélectionnée dans Paramètres).",
      };
      isPrinted.value = true;
    }
  } catch (error) {
    printStatus.value = {
      status: "error",
      confirmed: false,
      queued_jobs: 0,
      message: error?.response?.data?.detail || "Impression impossible.",
    };
  } finally {
    printing.value = false;
  }
}

const printStatusLabel = computed(() => {
  switch (printStatus.value?.status) {
    case "printed": return "Confirmé";
    case "queued": return "En attente";
    case "browser": return "Envoyé (navigateur)";
    case "error": return "Erreur d'impression";
    default: return "";
  }
});

const printStatusIcon = computed(() => {
  switch (printStatus.value?.status) {
    case "printed": return "mdi-check-circle";
    case "queued": return "mdi-clock-outline";
    case "browser": return "mdi-printer";
    case "error": return "mdi-alert-circle";
    default: return "mdi-information";
  }
});

function nextOrder() {
  lastSaleId.value = null;
  message.value = "Prêt pour une nouvelle commande.";
  isPrinted.value = false;
  savedCartSnapshot.value = [];
  previewSections.value = [];
  printStatus.value = null;
  showPrintHelp.value = false;
  lastTicketData = null;
}

onMounted(async () => {
  // S'assure que la liste des événements est chargée (au cas où on arrive directement ici).
  if (!eventStore.loaded) {
    try {
      await eventStore.load();
    } catch {
      /* géré par l'intercepteur 401 */
    }
  }
  if (!printerStore.loaded) {
    try {
      await printerStore.load();
    } catch {
      /* géré par l'intercepteur 401 */
    }
  }
  applyTicketHeader();
  await loadProducts();

  // Temps réel léger : recharge les produits (stock) toutes les 4 s pour
  // refléter les changements faits depuis d'autres appareils, sans recharger.
  pollTimer = setInterval(() => {
    loadProducts().catch(() => {});
  }, 4000);
});

let pollTimer = null;
onUnmounted(() => {
  if (pollTimer) clearInterval(pollTimer);
  window.removeEventListener("resize", fitPage);
  document.documentElement.classList.remove("checkout-fixed");
});

// ── Page à hauteur fixe : seules les sections Produits et Panier défilent ──
// Sur grand écran, la page occupe exactement la fenêtre (sous la barre du haut) ;
// sur téléphone (≤ 768 px), elle défile normalement.
const pageEl = ref(null);
const pageHeight = ref(0);
function fitPage() {
  const el = pageEl.value;
  if (!el || window.innerWidth <= 768) {
    pageHeight.value = 0;
    document.documentElement.classList.remove("checkout-fixed");
    return;
  }
  document.documentElement.classList.add("checkout-fixed");
  window.scrollTo(0, 0);
  const top = el.getBoundingClientRect().top;
  pageHeight.value = Math.max(360, Math.floor(window.innerHeight - top - 16));
}
onMounted(() => {
  fitPage();
  requestAnimationFrame(fitPage); // la barre du haut peut finir de s'afficher après
  window.addEventListener("resize", fitPage);
});
</script>

<style scoped>
/* ── Page fixe (grand écran) : seules les sections défilent ─────────────── */
.checkout-page.is-fixed {
  display: flex;
  flex-direction: column;
  min-height: 0;
}
.checkout-page.is-fixed > .grid-2 {
  flex: 1;
  min-height: 0;
  grid-template-rows: minmax(0, 1fr);
}
.checkout-page.is-fixed .products-panel {
  display: flex;
  flex-direction: column;
  min-height: 0;
}
.checkout-page.is-fixed .product-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
  padding-right: 0.35rem;
  margin-right: -0.35rem;
}
.checkout-page.is-fixed .cart-col {
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
}
/* Panier long : la liste défile, le total et « Valider » restent en bas. */
.checkout-page.is-fixed .cart-col :deep(.cart-footer) {
  position: sticky;
  bottom: 0;
  z-index: 2;
  padding-bottom: 0.2rem;
  box-shadow: 0 -10px 12px -12px rgba(0, 0, 0, 0.35);
}

/* ── Badge événement ────────────────────────────────────────────────────── */
.event-badge {
  display: inline-flex;
  align-items: center;
  gap: 0.3rem;
  font-size: 0.82rem;
  font-weight: 700;
  background: #f0f0f0;
  border: 1px solid var(--border);
  border-radius: 999px;
  padding: 0.2rem 0.7rem;
  color: #333;
}

/* ── Statut d'impression ────────────────────────────────────────────────── */
.print-status {
  display: flex;
  align-items: flex-start;
  gap: 0.6rem;
  padding: 0.7rem 1rem;
  border-radius: 8px;
  margin-bottom: 1rem;
  font-weight: 600;
}

.print-status.ps-printed {
  background: #f0fdf4;
  border: 1px solid #2f9e44;
  color: #1d6f2c;
}

.print-status.ps-queued {
  background: #fff8e6;
  border: 1px solid #c89500;
  color: #8a6800;
}

.print-status.ps-browser {
  background: #f0f7ff;
  border: 1px solid #1971c2;
  color: #154e8c;
}

.print-status.ps-error {
  background: #fff0f1;
  border: 1px solid #b00020;
  color: #8e0018;
}

.print-help {
  margin-top: 0.85rem;
  padding: 0.85rem 1rem;
  background: #f8f8f8;
  border: 1px solid #e3e3e3;
  border-radius: 8px;
}

/* ── Liste produits (lignes) ────────────────────────────────────────────── */
.product-list {
  display: flex;
  flex-direction: column;
  gap: 0.6rem;
}

.product-row {
  display: flex;
  align-items: center;
  gap: 0.85rem;
  padding: 0.6rem 0.75rem;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: #fff;
}
/* Stock bas : bordure et fond orangés, seulement sur le produit concerné. */
.product-row--low { border-color: #f59f00; background: #fff9eb; box-shadow: inset 4px 0 0 #f59f00; }
.product-row--out { border-color: #ffc9c9; background: #fff5f5; box-shadow: inset 4px 0 0 #e03131; }
.stock-alert {
  display: inline-flex;
  align-items: center;
  gap: 0.2rem;
  font-size: 0.8rem;
  font-weight: 800;
  border-radius: 999px;
  padding: 0.05rem 0.5rem;
}
.stock-alert--low { background: #f59f00; color: #fff; }
.stock-alert--out { background: #e03131; color: #fff; }

.product-thumb,
.product-thumb-placeholder {
  width: 56px;
  height: 56px;
  border-radius: 8px;
  object-fit: cover;
  flex-shrink: 0;
  display: block;
}

.product-thumb-placeholder {
  background: #f4f4f4;
  border: 1px dashed #ccc;
  display: flex;
  align-items: center;
  justify-content: center;
}

.product-info {
  flex: 1;
  min-width: 0;
}

.product-name {
  font-weight: 700;
  font-size: 1rem;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.product-meta {
  display: flex;
  gap: 0.85rem;
  align-items: center;
  flex-wrap: wrap;
  margin-top: 0.2rem;
}

.product-price {
  font-weight: 700;
  font-size: 1.05rem;
}

.product-stock {
  display: inline-flex;
  align-items: center;
  gap: 0.2rem;
  font-size: 0.85rem;
  font-weight: 600;
}

.product-row-actions {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  flex-shrink: 0;
}

.add-btn {
  display: flex;
  align-items: center;
  gap: 0.35rem;
  font-size: 1rem;
  font-weight: 700;
  padding: 0.6rem 1rem;
  min-height: 48px;
}

.deposit-tag {
  display: inline-flex;
  align-items: center;
  gap: 0.2rem;
  font-size: 0.78rem;
  font-weight: 700;
  color: #8a6800;
  background: #fdf1dc;
  border: 1px solid #e9c684;
  border-radius: 999px;
  padding: 0.1rem 0.45rem;
}

.btn-gift {
  background: #1971c2;
  color: #fff;
  border: none;
}

.btn-gift:hover:not(:disabled) {
  background: #155a9c;
}

.btn-gift:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.mini-actions {
  display: flex;
  flex-direction: column;
  gap: 0.3rem;
}

.mini-btn {
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 0.35rem;
  min-height: 0;
  width: 34px;
  height: 22px;
}

/* ── Aperçu ticket ──────────────────────────────────────────────────────── */
.ticket-previews {
  margin: 0 0 1.1rem;
  padding: 0.9rem;
  background: #f8f8f8;
  border: 1px solid #e3e3e3;
  border-radius: 8px;
}

.preview-label {
  display: flex;
  align-items: center;
  gap: 0.4rem;
  margin: 0 0 0.75rem;
  font-weight: 700;
  font-size: 0.9rem;
  color: #444;
}

.previews-grid {
  display: flex;
  gap: 1rem;
  flex-wrap: wrap;
}

.preview-item {
  display: flex;
  flex-direction: column;
  gap: 0.35rem;
}

.preview-num {
  font-size: 0.78rem;
  font-weight: 700;
  color: #666;
  text-transform: uppercase;
  letter-spacing: 0.04em;
}

/* ── Téléphone : lignes compactes, gros bouton Ajouter ──────────────────── */
@media (max-width: 640px) {
  .product-row {
    gap: 0.65rem;
    padding: 0.55rem 0.6rem;
  }

  .product-thumb,
  .product-thumb-placeholder {
    width: 52px;
    height: 52px;
  }

  .product-name {
    font-size: 0.95rem;
  }

  .product-meta {
    gap: 0.6rem;
  }

  .add-btn {
    padding: 0.5rem 0.7rem;
    font-size: 0.92rem;
    min-height: 46px;
  }

  .mini-btn {
    width: 38px;
    height: 22px;
  }
}

/* ── Téléphone : nom et prix en haut, boutons sur toute la largeur dessous ── */
@media (max-width: 640px) {
  .product-row {
    flex-wrap: wrap;
    row-gap: 0.55rem;
  }
  .product-thumb,
  .product-thumb-placeholder {
    width: 44px;
    height: 44px;
  }
  .product-meta {
    flex-wrap: wrap;
    row-gap: 0.2rem;
  }
  .product-row-actions {
    width: 100%;
    flex-shrink: 1;
  }
  .product-row-actions .add-btn {
    flex: 1;
    justify-content: center;
    min-height: 42px;
    padding: 0.45rem 0.6rem;
  }
  .mini-actions {
    flex-direction: row;
  }
  .mini-btn {
    width: 40px;
    height: 42px;
  }
}
</style>
