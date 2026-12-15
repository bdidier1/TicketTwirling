<template>
  <section class="panel">
    <div class="top-actions">
      <h2 style="display:flex;align-items:center;gap:0.5rem;margin:0">
        <v-icon size="22">mdi-receipt-text</v-icon>
        Commandes passées
      </h2>
      <RouterLink to="/checkout">
        <button class="secondary" style="display:flex;align-items:center;gap:0.4rem">
          <v-icon size="15">mdi-cash-register</v-icon>
          Retour caisse
        </button>
      </RouterLink>
    </div>

    <!-- ── Filtres ──────────────────────────────────────────────────────── -->
    <div class="filters-row">
      <div class="filter-field">
        <v-icon size="15" class="filter-icon">mdi-pound</v-icon>
        <input
          v-model="filterTicket"
          placeholder="N° ticket…"
          style="padding-left: 1.9rem"
        />
      </div>
      <div class="filter-field">
        <v-icon size="15" class="filter-icon">mdi-calendar</v-icon>
        <input
          v-model="filterDate"
          placeholder="Date (ex: 13/06)…"
          style="padding-left: 1.9rem"
        />
      </div>
      <div class="filter-field" style="max-width: 130px">
        <v-icon size="15" class="filter-icon">mdi-package-variant</v-icon>
        <input
          v-model.number="filterArticlesMin"
          type="number"
          min="0"
          placeholder="Articles ≥"
          style="padding-left: 1.9rem"
        />
      </div>
      <div class="filter-field" style="max-width: 140px">
        <v-icon size="15" class="filter-icon">mdi-currency-eur</v-icon>
        <input
          v-model.number="filterTotalMin"
          type="number"
          min="0"
          step="0.01"
          placeholder="Total ≥ (€)"
          style="padding-left: 1.9rem"
        />
      </div>
      <button
        v-if="hasActiveFilters"
        class="secondary"
        style="display:flex;align-items:center;gap:0.3rem;white-space:nowrap"
        @click="clearFilters"
      >
        <v-icon size="14">mdi-close</v-icon>
        Effacer
      </button>
    </div>

    <p v-if="filteredOrders.length === 0 && orders.length > 0" style="color:#888;margin:0.75rem 0 0;font-size:0.9rem">
      Aucune commande ne correspond aux filtres.
    </p>

    <!-- ── Tableau ────────────────────────────────────────────────────────── -->
    <div class="table-scroll">
      <table class="table-card">
        <thead>
          <tr>
            <th>Ticket</th>
            <th>Date commande</th>
            <th>Date impression</th>
            <th>Articles</th>
            <th>Total</th>
            <th>Actions</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="order in filteredOrders" :key="order.id">
            <td data-label="Ticket" style="font-weight:700">#{{ order.id }}</td>
            <td data-label="Commande">{{ formatDate(order.created_at) }}</td>
            <td data-label="Imprimé">{{ order.printed_at ? formatDate(order.printed_at) : 'Non imprimé' }}</td>
            <td data-label="Articles">{{ order.items_count }}</td>
            <td data-label="Total" style="font-weight:700">{{ toCurrency(order.total_amount) }}</td>
            <td style="display:flex;gap:0.4rem;flex-wrap:wrap">
              <button class="secondary" style="display:flex;align-items:center;gap:0.35rem" @click="reprint(order)">
                <v-icon size="15">mdi-printer</v-icon>
                Réimprimer
              </button>
              <button class="btn-danger" style="display:flex;align-items:center;gap:0.35rem" @click="promptDelete(order)">
                <v-icon size="15">mdi-trash-can</v-icon>
                Supprimer
              </button>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <small v-if="message" style="display:block;margin-top:0.5rem">{{ message }}</small>
    <small v-if="errorMessage" class="error" style="display:block;margin-top:0.5rem">{{ errorMessage }}</small>
  </section>

  <!-- ── Dialog réimpression ─────────────────────────────────────────────── -->
  <v-dialog v-model="reprintDialog" max-width="620">
    <v-card>
      <v-card-title style="display:flex;align-items:center;gap:0.5rem;font-weight:700;padding:1rem 1.25rem 0.25rem">
        <v-icon size="20">mdi-printer</v-icon>
        Réimprimer la commande #{{ reprintSale?.id }}
      </v-card-title>
      <v-card-text class="pa-4">
        <label>Quel ticket réimprimer ?</label>
        <select v-model="reprintChoice" style="margin-bottom:1rem">
          <option v-for="opt in reprintChoices" :key="String(opt.value)" :value="opt.value">
            {{ opt.label }}
          </option>
        </select>

        <div v-if="reprintSections.length" class="reprint-previews">
          <div v-for="(html, i) in reprintSections" :key="i" class="reprint-preview-item">
            <span v-if="reprintSections.length > 1" class="preview-num">
              Ticket {{ i + 1 }} / {{ reprintSections.length }}
            </span>
            <TicketPreview :html="html" />
          </div>
        </div>

        <div v-if="reprintStatus" class="reprint-status" :class="`ps-${reprintStatus.status}`">
          <v-icon size="16">{{ reprintStatus.status === 'printed' ? 'mdi-check-circle' : reprintStatus.status === 'queued' ? 'mdi-clock-outline' : reprintStatus.status === 'error' ? 'mdi-alert-circle' : 'mdi-printer' }}</v-icon>
          {{ reprintStatus.message }}
        </div>

        <div style="display:flex;gap:0.75rem;margin-top:1rem">
          <button class="btn-success" :disabled="reprinting" style="display:flex;align-items:center;gap:0.4rem" @click="doReprint">
            <v-icon size="16">{{ reprinting ? 'mdi-loading mdi-spin' : 'mdi-printer' }}</v-icon>
            {{ reprinting ? 'Impression…' : 'Imprimer' }}
          </button>
          <button class="secondary" @click="reprintDialog = false">Fermer</button>
        </div>
      </v-card-text>
    </v-card>
  </v-dialog>

  <!-- ── Dialog confirmation suppression ─────────────────────────────────── -->
  <v-dialog v-model="deleteDialog" max-width="420">
    <v-card class="pa-1">
      <v-card-title style="font-size:1rem;font-weight:700;padding:1rem 1.25rem 0.5rem;display:flex;align-items:center;gap:0.5rem;color:#b00020">
        <v-icon color="error" size="22">mdi-alert-circle</v-icon>
        Supprimer la commande #{{ deletingOrder?.id }} ?
      </v-card-title>
      <v-card-text style="color:#444;padding:0 1.25rem 0.5rem">
        Cette commande et tous ses articles seront définitivement supprimés. Cette action est irréversible.
      </v-card-text>
      <v-card-actions style="padding:0.5rem 1.25rem 1rem;justify-content:flex-end;gap:0.5rem">
        <button class="secondary" @click="deleteDialog = false">Annuler</button>
        <button class="btn-danger" style="display:flex;align-items:center;gap:0.35rem" @click="confirmDelete">
          <v-icon size="14">mdi-trash-can</v-icon>
          Supprimer
        </button>
      </v-card-actions>
    </v-card>
  </v-dialog>
</template>

<script setup>
import { computed, onMounted, ref, watch } from "vue";
import { onLiveChange } from "../utils/liveSync";
import { RouterLink } from "vue-router";

import { salesApi } from "../api/sales";
import { printerApi } from "../api/printer";
import {
  getGlobalSections,
  getPerProductSections,
  buildPerProductSection,
  setTicketHeader,
  printHtmlSections,
} from "../utils/ticketPrinter";
import { toCurrency } from "../utils/currency";
import { resolveImageUrl } from "../utils/resolveUrl";
import { useEventStore } from "../stores/eventStore";
import { usePrinterStore } from "../stores/printerStore";
import TicketPreview from "../components/TicketPreview.vue";

const eventStore = useEventStore();
const printerStore = usePrinterStore();
const orders = ref([]);
const message = ref("");
const errorMessage = ref("");

/* ─── Filtres ───────────────────────────────────────────────────────────── */
const filterTicket = ref("");
const filterDate = ref("");
const filterArticlesMin = ref(null);
const filterTotalMin = ref(null);

const hasActiveFilters = computed(() =>
  filterTicket.value.trim() !== "" ||
  filterDate.value.trim() !== "" ||
  filterArticlesMin.value !== null ||
  filterTotalMin.value !== null
);

function clearFilters() {
  filterTicket.value = "";
  filterDate.value = "";
  filterArticlesMin.value = null;
  filterTotalMin.value = null;
}

const filteredOrders = computed(() => {
  let list = orders.value;

  if (filterTicket.value.trim()) {
    const t = filterTicket.value.trim().replace("#", "");
    list = list.filter((o) => String(o.id).includes(t));
  }

  if (filterDate.value.trim()) {
    const d = filterDate.value.trim().toLowerCase();
    list = list.filter((o) => formatDate(o.created_at).toLowerCase().includes(d));
  }

  if (filterArticlesMin.value !== null && filterArticlesMin.value !== "") {
    list = list.filter((o) => o.items_count >= Number(filterArticlesMin.value));
  }

  if (filterTotalMin.value !== null && filterTotalMin.value !== "") {
    list = list.filter((o) => Number(o.total_amount) >= Number(filterTotalMin.value));
  }

  return list;
});

function formatDate(value) {
  return new Date(value).toLocaleString("fr-FR", { timeZone: "Europe/Paris" });
}

async function loadOrders() {
  const { data } = await salesApi.history(eventStore.currentEventId);
  orders.value = data;
}
// Commandes passées sur un autre PC : ajoutées sans recharger la page.
onLiveChange(loadOrders);

/* ─── Réimpression (popup : choix du ticket + aperçu) ───────────────────── */
const reprintDialog = ref(false);
const reprintSale = ref(null); // détails de la vente (items)
const reprintTicketData = ref(null); // raw_text (pour l'aperçu global)
const reprintChoice = ref("all"); // "all" | "global" | <product_id>
const reprintStatus = ref(null);
const reprinting = ref(false);

// Applique l'en-tête (logo + texte) de l'événement courant pour l'aperçu.
function applyHeaderFromEvent() {
  const ev = eventStore.currentEvent;
  setTicketHeader(
    ev ? { logoUrl: ev.logo_url ? resolveImageUrl(ev.logo_url) : null, text: ev.ticket_header_text || "" } : null
  );
}

function reprintDateStr() {
  return (
    reprintTicketData.value?.raw_text
      ?.split("\n")
      .find((l) => l.startsWith("Date:"))
      ?.replace("Date:", "")
      .trim() || new Date().toLocaleString("fr-FR", { timeZone: "Europe/Paris" })
  );
}

// Items de la vente au format attendu par les constructeurs de ticket.
const reprintCartItems = computed(() =>
  (reprintSale.value?.items || []).map((it) => ({
    productId: it.product_id,
    name: it.product_name,
    quantity: Number(it.quantity),
    unitPrice: Number(it.unit_price),
    lineTotal: Number(it.line_total),
  }))
);

// Choix proposés dans le menu déroulant.
const reprintChoices = computed(() => {
  const items = reprintCartItems.value;
  const list = [{ value: "all", label: `Tous les tickets (1 par article, ${totalUnits(items)} au total)` }];
  if (items.length > 1) list.push({ value: "global", label: "Ticket récapitulatif (avec total)" });
  for (const it of items) {
    list.push({ value: it.productId, label: `${it.name} (×${it.quantity})` });
  }
  return list;
});

function totalUnits(items) {
  return items.reduce((s, i) => s + Number(i.quantity || 0), 0);
}

// Aperçu en fonction du choix.
const reprintSections = computed(() => {
  if (!reprintSale.value) return [];
  const saleId = reprintSale.value.id;
  const dateStr = reprintDateStr();
  if (reprintChoice.value === "global" && reprintTicketData.value) {
    return getGlobalSections(reprintTicketData.value);
  }
  if (reprintChoice.value === "all") {
    return getPerProductSections(reprintCartItems.value, saleId, dateStr);
  }
  // Un article précis : un seul ticket (1 unité).
  const it = reprintCartItems.value.find((c) => c.productId === reprintChoice.value);
  if (!it) return [];
  return [buildPerProductSection({ ...it, quantity: 1, lineTotal: it.unitPrice }, saleId, dateStr, 0)];
});

async function reprint(order) {
  errorMessage.value = "";
  reprintStatus.value = null;
  reprintChoice.value = "all";
  reprinting.value = false;
  applyHeaderFromEvent();
  try {
    const [details, ticket] = await Promise.all([
      salesApi.getById(order.id),
      printerApi.ticket(order.id),
    ]);
    reprintSale.value = details.data;
    reprintTicketData.value = ticket.data;
    // Par défaut : 1 ticket si un seul article, sinon « tous ».
    reprintChoice.value = reprintCartItems.value.length <= 1 && reprintCartItems.value[0]
      ? reprintCartItems.value[0].productId
      : "all";
    reprintDialog.value = true;
  } catch (error) {
    errorMessage.value = error?.response?.data?.detail || "Impossible de charger la commande.";
  }
}

async function doReprint() {
  if (!reprintSale.value || reprinting.value) return;
  reprinting.value = true;
  reprintStatus.value = null;

  const saleId = reprintSale.value.id;
  const printerName = printerStore.printerName;

  // Déduit le mode backend + l'article ciblé selon le choix.
  let mode = "single";
  let productId = null;
  if (reprintChoice.value === "all") mode = "per-product";
  else if (reprintChoice.value === "global") mode = "single";
  else {
    mode = "item";
    productId = reprintChoice.value;
  }

  try {
    if (printerName) {
      const { data } = await printerApi.printSale(saleId, printerName, mode, productId, true);
      reprintStatus.value = data;
    } else {
      await printHtmlSections(reprintSections.value);
      reprintStatus.value = { status: "browser", message: "Envoyé via le navigateur (aucune imprimante configurée)." };
    }
    await loadOrders();
  } catch (error) {
    reprintStatus.value = {
      status: "error",
      message: error?.response?.data?.detail || "Impression impossible.",
    };
  } finally {
    reprinting.value = false;
  }
}

/* ─── Suppression ───────────────────────────────────────────────────────── */
const deleteDialog = ref(false);
const deletingOrder = ref(null);

function promptDelete(order) {
  deletingOrder.value = order;
  deleteDialog.value = true;
}

async function confirmDelete() {
  if (!deletingOrder.value) return;
  errorMessage.value = "";
  try {
    await salesApi.remove(deletingOrder.value.id);
    message.value = `Commande #${deletingOrder.value.id} supprimée.`;
    await loadOrders();
  } catch (error) {
    errorMessage.value = error?.response?.data?.detail || "Suppression impossible.";
  } finally {
    deleteDialog.value = false;
    deletingOrder.value = null;
  }
}

watch(() => eventStore.currentEventId, loadOrders);

onMounted(async () => {
  try {
    if (!eventStore.loaded) await eventStore.load();
    if (!printerStore.loaded) await printerStore.load();
  } catch {
    /* géré par l'intercepteur 401 */
  }
  await loadOrders();
});
</script>

<style scoped>
/* ── Réimpression ───────────────────────────────────────────────────────── */
.reprint-previews {
  display: flex;
  gap: 1rem;
  flex-wrap: wrap;
  max-height: 360px;
  overflow-y: auto;
  padding: 0.75rem;
  background: #f8f8f8;
  border: 1px solid #e3e3e3;
  border-radius: 8px;
}

.reprint-preview-item {
  display: flex;
  flex-direction: column;
  gap: 0.35rem;
}

.preview-num {
  font-size: 0.78rem;
  font-weight: 700;
  color: #666;
  text-transform: uppercase;
}

.reprint-status {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  margin-top: 1rem;
  padding: 0.6rem 0.9rem;
  border-radius: 6px;
  font-weight: 600;
}

.reprint-status.ps-printed { background: #f0fdf4; border: 1px solid #2f9e44; color: #1d6f2c; }
.reprint-status.ps-queued { background: #fff8e6; border: 1px solid #c89500; color: #8a6800; }
.reprint-status.ps-browser { background: #f0f7ff; border: 1px solid #1971c2; color: #154e8c; }
.reprint-status.ps-error { background: #fff0f1; border: 1px solid #b00020; color: #8e0018; }

/* ── Filtres ────────────────────────────────────────────────────────────── */
.filters-row {
  display: flex;
  gap: 0.6rem;
  flex-wrap: wrap;
  align-items: flex-end;
  margin: 1rem 0 0.75rem;
  padding: 0.85rem 1rem;
  background: #f8f8f8;
  border: 1px solid #ebebeb;
  border-radius: 8px;
}

.filter-field {
  position: relative;
  flex: 1;
  min-width: 140px;
}

.filter-icon {
  position: absolute;
  left: 0.55rem;
  top: 50%;
  transform: translateY(-50%);
  color: #888;
  pointer-events: none;
}

.filter-field input {
  width: 100%;
}

@media (max-width: 640px) {
  .filters-row {
    flex-direction: column;
  }

  .filter-field {
    width: 100%;
    max-width: unset !important;
  }
}
</style>
