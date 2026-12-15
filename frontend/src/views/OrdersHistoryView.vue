<template>
  <section class="panel">
    <div class="top-actions">
      <h2 style="display:flex;align-items:center;gap:0.5rem;margin:0">
        <v-icon size="22">mdi-receipt-text</v-icon>
        Historique des commandes
      </h2>
      <div class="head-actions">
        <ExportMenu :load="loadExport" period-label="Toutes les ventes" />
        <RouterLink to="/checkout">
          <button class="secondary" style="display:flex;align-items:center;gap:0.4rem">
            <v-icon size="15">mdi-cash-register</v-icon>
            Retour caisse
          </button>
        </RouterLink>
      </div>
    </div>

    <!-- ── Afficher : vendues seulement / toutes ──────────────────────────── -->
    <div class="view-switch">
      <button :class="{ active: !showDeleted }" @click="showDeleted = false">
        <v-icon size="16">mdi-check-circle</v-icon>
        Vendues
        <span class="count">{{ soldCount }}</span>
      </button>
      <button :class="{ active: showDeleted }" @click="showDeleted = true">
        <v-icon size="16">mdi-format-list-bulleted</v-icon>
        Toutes, supprimées comprises
        <span class="count">{{ orders.length }}</span>
      </button>
      <span v-if="deletedCount" class="deleted-note">
        {{ deletedCount }} commande{{ deletedCount > 1 ? 's' : '' }} supprimée{{ deletedCount > 1 ? 's' : '' }}
      </span>
    </div>

    <!-- ── Filtres ──────────────────────────────────────────────────────── -->
    <div class="filters-row">
      <div class="filter-field" style="max-width: 130px">
        <v-icon size="15" class="filter-icon">mdi-pound</v-icon>
        <input v-model="filterTicket" placeholder="N° ticket" style="padding-left: 1.9rem" />
      </div>
      <div class="filter-field" style="max-width: 170px">
        <v-icon size="15" class="filter-icon">mdi-calendar</v-icon>
        <input v-model="filterDate" placeholder="Date (ex : 13/06)" style="padding-left: 1.9rem" />
      </div>
      <select v-model="filterSeller" class="filter-select">
        <option value="">Tous les vendeurs</option>
        <option v-for="v in sellers" :key="v" :value="v">{{ v }}</option>
      </select>
      <select v-model="filterPoste" class="filter-select">
        <option value="">Toutes les caisses</option>
        <option v-for="v in postes" :key="v" :value="v">{{ v }}</option>
      </select>
      <select v-model="filterPayment" class="filter-select">
        <option value="">Tous les paiements</option>
        <option v-for="p in PAYMENTS" :key="p.id" :value="p.id">{{ p.label }}</option>
      </select>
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

    <p v-if="filteredOrders.length === 0" style="color:#888;margin:0.75rem 0 0;font-size:0.9rem">
      {{ orders.length ? 'Aucune commande ne correspond.' : 'Aucune commande pour le moment.' }}
    </p>

    <!-- ── Tableau ────────────────────────────────────────────────────────── -->
    <div class="table-scroll">
      <table class="table-card orders-table">
        <thead>
          <tr>
            <th>Ticket</th>
            <th>Date</th>
            <th>Vendeur</th>
            <th>Caisse</th>
            <th>Paiement</th>
            <th>Articles</th>
            <th>Total</th>
            <th>Impression</th>
            <th>Actions</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="order in filteredOrders" :key="order.id" :class="{ 'row-deleted': order.deleted }">
            <td data-label="Ticket" style="font-weight:700;white-space:nowrap">
              #{{ order.id }}
              <span v-if="order.deleted" class="badge-deleted" :title="deletedTitle(order)">Supprimée</span>
            </td>
            <td data-label="Date" style="white-space:nowrap">{{ formatDate(order.created_at) }}</td>
            <td data-label="Vendeur">{{ order.username || '?' }}</td>
            <td data-label="Caisse">{{ order.poste || '?' }}</td>
            <td data-label="Paiement">
              <span class="pay-chip"><v-icon size="14">{{ paymentIcon(order.payment_method) }}</v-icon>{{ paymentLabel(order.payment_method) }}</span>
            </td>
            <td data-label="Articles" :title="itemsTitle(order)">{{ order.items_count }}</td>
            <td data-label="Total" class="total-cell">{{ toCurrency(order.total_amount) }}</td>
            <td data-label="Impression">
              <span class="print-chip" :class="'pc-' + printState(order).cls" :title="printTitle(order)">
                <v-icon size="14">{{ printState(order).icon }}</v-icon>
                {{ printState(order).label }}
              </span>
            </td>
            <td style="display:flex;gap:0.4rem;flex-wrap:wrap">
              <button class="secondary icon-btn" title="Détails de la commande" @click="openDetails(order)">
                <v-icon size="16">mdi-information-outline</v-icon>
              </button>
              <template v-if="!order.deleted">
                <button class="secondary" style="display:flex;align-items:center;gap:0.35rem" @click="reprint(order)">
                  <v-icon size="15">mdi-printer</v-icon>
                  Réimprimer
                </button>
                <button class="btn-danger" style="display:flex;align-items:center;gap:0.35rem" @click="promptDelete(order)">
                  <v-icon size="15">mdi-trash-can</v-icon>
                  Supprimer
                </button>
              </template>
              <button
                v-else
                class="btn-success"
                style="display:flex;align-items:center;gap:0.35rem"
                :disabled="restoringId === order.id"
                @click="restore(order)"
              >
                <v-icon size="15">{{ restoringId === order.id ? 'mdi-loading mdi-spin' : 'mdi-restore' }}</v-icon>
                Réactiver
              </button>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <small v-if="message" style="display:block;margin-top:0.5rem">{{ message }}</small>
    <small v-if="errorMessage" class="error" style="display:block;margin-top:0.5rem">{{ errorMessage }}</small>
  </section>

  <!-- ── Détails d'une commande ─────────────────────────────────────────── -->
  <v-dialog v-model="detailsDialog" max-width="560">
    <v-card v-if="details">
      <v-card-title style="display:flex;align-items:center;gap:0.5rem;font-weight:700;padding:1rem 1.25rem 0.25rem">
        <v-icon size="20">mdi-receipt-text</v-icon>
        Commande #{{ details.id }}
        <span v-if="details.deleted" class="badge-deleted">Supprimée</span>
      </v-card-title>
      <v-card-text class="pa-4">
        <div class="details-grid">
          <span>Date</span><strong>{{ formatDate(details.created_at) }}</strong>
          <span>Vendeur</span><strong>{{ details.username || 'Non enregistré' }}</strong>
          <span>Caisse</span><strong>{{ details.poste || 'Non enregistrée' }}</strong>
          <span>Paiement</span><strong>{{ paymentLabel(details.payment_method) }}</strong>
          <span>Total</span><strong>{{ toCurrency(details.total_amount) }}</strong>
          <template v-if="details.deleted">
            <span>Supprimée</span><strong>{{ deletedTitle(details) }}</strong>
          </template>
        </div>

        <h4 class="details-h">Articles</h4>
        <ul class="details-list">
          <li v-for="(it, i) in details.items" :key="i">
            <span>{{ it.quantity }} × {{ it.product_name }}</span>
            <strong>{{ Number(it.line_total) === 0 ? 'Offert' : toCurrency(it.line_total) }}</strong>
          </li>
        </ul>

        <h4 class="details-h">Impressions</h4>
        <p v-if="!details.prints?.length" style="color:#888;margin:0">
          {{ details.printed_at ? 'Imprimée le ' + formatDate(details.printed_at) + ' (sans détail).' : 'Jamais imprimée.' }}
        </p>
        <ul v-else class="details-list">
          <li v-for="(pr, i) in details.prints" :key="i">
            <span>
              {{ formatDate(pr.at) }} · {{ pr.action === 'reprint' ? 'Réimpression' : 'Impression' }} par {{ pr.username }}
              <small v-if="pr.printer_name" style="display:block;color:#888">{{ pr.printer_name }}</small>
              <small v-if="pr.detail" style="display:block;color:#b00020">{{ pr.detail }}</small>
            </span>
            <span class="print-chip" :class="'pc-' + (PRINT_STATUS[pr.status]?.cls || 'none')">
              {{ PRINT_STATUS[pr.status]?.label || pr.status }}
            </span>
          </li>
        </ul>

        <div style="display:flex;justify-content:flex-end;margin-top:1rem">
          <button class="secondary" @click="detailsDialog = false">Fermer</button>
        </div>
      </v-card-text>
    </v-card>
  </v-dialog>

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
        Elle sort des chiffres et ses articles reviennent en stock. Elle reste visible (grisée)
        dans l'historique et peut être réactivée à tout moment. Son numéro ne sera jamais redonné.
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
import ExportMenu from "../components/ExportMenu.vue";
import { PAYMENTS, paymentLabel, paymentIcon } from "../utils/payment";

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
import { ticketLayout } from "../utils/eventOptions";
import { useEventStore } from "../stores/eventStore";
import { usePrinterStore } from "../stores/printerStore";
import TicketPreview from "../components/TicketPreview.vue";

const eventStore = useEventStore();
const printerStore = usePrinterStore();
const orders = ref([]);
const message = ref("");
const errorMessage = ref("");

/* ─── Affichage et filtres ─────────────────────────────────────────────── */
const showDeleted = ref(false);
const filterTicket = ref("");
const filterDate = ref("");
const filterSeller = ref("");
const filterPoste = ref("");
const filterPayment = ref("");

const deletedCount = computed(() => orders.value.filter((o) => o.deleted).length);
const soldCount = computed(() => orders.value.length - deletedCount.value);
const uniq = (key) => [...new Set(orders.value.map((o) => o[key]).filter(Boolean))].sort((a, b) => a.localeCompare(b, "fr"));
const sellers = computed(() => uniq("username"));
const postes = computed(() => uniq("poste"));

const hasActiveFilters = computed(
  () => !!(filterTicket.value.trim() || filterDate.value.trim() || filterSeller.value || filterPoste.value || filterPayment.value)
);

function clearFilters() {
  filterTicket.value = "";
  filterDate.value = "";
  filterSeller.value = "";
  filterPoste.value = "";
  filterPayment.value = "";
}

const filteredOrders = computed(() => {
  let list = showDeleted.value ? orders.value : orders.value.filter((o) => !o.deleted);
  if (filterTicket.value.trim()) {
    const t = filterTicket.value.trim().replace("#", "");
    list = list.filter((o) => String(o.id).includes(t));
  }
  if (filterDate.value.trim()) {
    const d = filterDate.value.trim().toLowerCase();
    list = list.filter((o) => formatDate(o.created_at).toLowerCase().includes(d));
  }
  if (filterSeller.value) list = list.filter((o) => o.username === filterSeller.value);
  if (filterPoste.value) list = list.filter((o) => o.poste === filterPoste.value);
  if (filterPayment.value) list = list.filter((o) => o.payment_method === filterPayment.value);
  return list;
});

/* ─── Impression : dernier état connu ──────────────────────────────────── */
const PRINT_STATUS = {
  printed: { label: "Imprimé", cls: "ok", icon: "mdi-check-circle" },
  queued: { label: "En attente", cls: "wait", icon: "mdi-clock-outline" },
  error: { label: "Erreur", cls: "err", icon: "mdi-alert-circle" },
};

function printState(order) {
  const last = order.prints?.[order.prints.length - 1];
  if (last) {
    const st = PRINT_STATUS[last.status] || PRINT_STATUS.printed;
    const n = order.prints.filter((p) => p.status !== "error").length;
    return { ...st, label: n > 1 && last.status !== "error" ? `${st.label} ×${n}` : st.label };
  }
  if (order.printed_at) return PRINT_STATUS.printed;
  return { label: "Non imprimé", cls: "none", icon: "mdi-printer-off" };
}

function printTitle(order) {
  return (order.prints || [])
    .map((p) => `${formatDate(p.at)} · ${p.username} · ${PRINT_STATUS[p.status]?.label || p.status}${p.printer_name ? " · " + p.printer_name : ""}`)
    .join("\n");
}

function itemsTitle(order) {
  return (order.items || []).map((i) => `${i.quantity} × ${i.name}${i.offered ? " (offert)" : ""}`).join("\n");
}

function deletedTitle(order) {
  return `par ${order.deleted_by || "?"} le ${order.deleted_at ? formatDate(order.deleted_at) : "?"}`;
}

/* ─── Détails ──────────────────────────────────────────────────────────── */
const detailsDialog = ref(false);
const details = ref(null);

async function openDetails(order) {
  errorMessage.value = "";
  try {
    const { data } = await salesApi.getById(order.id);
    details.value = data;
    detailsDialog.value = true;
  } catch (error) {
    errorMessage.value = error?.response?.data?.detail || "Impossible de charger la commande.";
  }
}

/* ─── Réactivation ─────────────────────────────────────────────────────── */
const restoringId = ref(null);

async function restore(order) {
  restoringId.value = order.id;
  errorMessage.value = "";
  message.value = "";
  try {
    await salesApi.restore(order.id);
    message.value = `Commande #${order.id} réactivée.`;
    await loadOrders();
  } catch (error) {
    errorMessage.value = error?.response?.data?.detail || "Réactivation impossible.";
  } finally {
    restoringId.value = null;
  }
}

/* ─── Export ───────────────────────────────────────────────────────────── */
async function loadExport() {
  const { data } = await salesApi.exportData(eventStore.currentEventId);
  return data;
}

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
  setTicketHeader(ticketLayout(ev));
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
    message.value = `Commande #${deletingOrder.value.id} supprimée (visible dans « Toutes »).`;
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
/* ── Historique ─────────────────────────────────────────────────────────── */
.head-actions { display: flex; gap: 0.5rem; align-items: center; flex-wrap: wrap; }
.view-switch {
  display: flex;
  align-items: center;
  gap: 0.4rem;
  flex-wrap: wrap;
  margin: 1rem 0 0.25rem;
}
.view-switch button {
  display: inline-flex;
  align-items: center;
  gap: 0.4rem;
  background: #fff;
  border: 1px solid #ced4da;
  color: #333;
  border-radius: 999px;
  padding: 0.45rem 0.9rem;
  font-weight: 600;
  font-size: 0.9rem;
}
.view-switch button.active { background: #2f9e44; border-color: #2f9e44; color: #fff; }
.view-switch .count {
  background: rgba(0, 0, 0, 0.08);
  border-radius: 999px;
  padding: 0 0.45rem;
  font-size: 0.78rem;
}
.view-switch button.active .count { background: rgba(255, 255, 255, 0.25); }
.deleted-note { color: #888; font-size: 0.85rem; margin-left: 0.4rem; }
.filter-select { max-width: 190px; min-width: 0; }
.row-deleted td { color: #9a9a9a; background: #fafafa; }
.row-deleted .total-cell { text-decoration: line-through; }
.total-cell { font-weight: 700; white-space: nowrap; }
.badge-deleted {
  display: inline-block;
  margin-left: 0.35rem;
  background: #f1f3f5;
  color: #868e96;
  border: 1px solid #dee2e6;
  border-radius: 999px;
  font-size: 0.72rem;
  font-weight: 700;
  padding: 0 0.45rem;
  vertical-align: middle;
}
.pay-chip, .print-chip {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  white-space: nowrap;
  font-size: 0.85rem;
}
.print-chip { font-weight: 600; border-radius: 999px; padding: 0.1rem 0.5rem; }
.pc-ok { background: #ebfbee; color: #2b8a3e; }
.pc-wait { background: #fff9db; color: #8a6800; }
.pc-err { background: #fff0f1; color: #b00020; }
.pc-none { background: #f1f3f5; color: #868e96; }
.icon-btn { padding: 0.4rem 0.5rem; display: inline-flex; align-items: center; }
.details-grid {
  display: grid;
  grid-template-columns: auto 1fr;
  gap: 0.35rem 1rem;
  font-size: 0.95rem;
}
.details-grid span { color: #777; }
.details-h { margin: 1.1rem 0 0.4rem; font-size: 0.95rem; }
.details-list { list-style: none; margin: 0; padding: 0; }
.details-list li {
  display: flex;
  justify-content: space-between;
  align-items: flex-start;
  gap: 0.75rem;
  padding: 0.4rem 0;
  border-bottom: 1px solid #f1f3f5;
}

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
