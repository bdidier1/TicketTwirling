<template>
  <section class="panel" style="display: flex; flex-direction: column; gap: 0">
    <h2 style="display: flex; align-items: center; gap: 0.5rem; margin-top: 0; margin-bottom: 1rem">
      <v-icon size="22">mdi-cart</v-icon>
      Panier client
      <button
        v-if="voice"
        class="secondary voice-btn voice-btn--cart"
        style="margin-left: auto"
        title="Dites ce que prend le client : aperçu avant d'ajouter au panier"
        @click="emit('voice')"
      >
        <v-icon size="16">mdi-cart-plus</v-icon>
        Panier en vocal
        <span class="beta-badge">bêta</span>
      </button>
    </h2>

    <p v-if="items.length === 0" style="color: #888; margin: 0 0 1rem">
      Le panier est vide.
    </p>

    <div v-else class="table-scroll">
      <table class="table-card cart-table" style="margin-bottom: 0.75rem">
        <thead>
          <tr>
            <th>Produit</th>
            <th>Qté</th>
            <th>Prix unit.</th>
            <th>Sous-total</th>
            <th></th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="item in items" :key="lineKeyOf(item)">
            <td data-label="Produit" class="cart-name" style="font-weight: 600">
              {{ item.name }}
              <span v-if="item.free" class="gift-badge">
                <v-icon size="12">mdi-gift</v-icon> Offert
              </span>
            </td>
            <td data-label="Qté" class="cart-qty">
              <input
                style="max-width: 72px"
                type="number"
                min="1"
                :value="item.quantity"
                @input="onQtyInput(lineKeyOf(item), $event.target.value)"
              />
            </td>
            <td data-label="Prix" class="cart-unit">{{ toCurrency(item.unitPrice) }}</td>
            <td data-label="Sous-total" class="cart-sub" style="font-weight: 600">{{ toCurrency(item.lineTotal) }}</td>
            <td class="cart-remove">
              <button
                class="btn-danger"
                style="display: flex; align-items: center; gap: 0.3rem"
                title="Retirer du panier"
                @click="$emit('remove', lineKeyOf(item))"
              >
                <v-icon size="15">mdi-trash-can</v-icon>
                <span class="remove-label">Retirer</span>
              </button>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <!-- Total -->
    <div class="cart-total-block">
      <span class="cart-total-label">
        <v-icon size="22" style="vertical-align: middle; margin-right: 4px">mdi-sigma</v-icon>
        Total panier
      </span>
      <span class="cart-total-amount">{{ toCurrency(total) }}</span>
    </div>

    <!-- ── Mode de paiement ──────────────────────────────────────────────── -->
    <div v-if="total > 0 && payments" class="pay-block">
      <p class="pay-label">
        <v-icon size="15">mdi-wallet-outline</v-icon>
        Paiement
      </p>
      <div class="pay-toggle">
        <button
          v-for="p in PAYMENTS"
          :key="p.id"
          :class="['pay-btn', { 'pay-active': payment === p.id }]"
          @click="payment = p.id"
        >
          <v-icon size="18">{{ p.icon }}</v-icon>
          {{ p.label }}
        </button>
      </div>
    </div>

    <!-- ── Rendu de monnaie (espèces) ────────────────────────────────────── -->
    <div v-if="total > 0 && cashChange && (!payments || payment === 'especes')" class="cash-block">
      <label class="cash-label" for="cash-received">
        <v-icon size="16">mdi-cash</v-icon>
        Montant reçu du client
      </label>
      <div class="cash-input-row">
        <input
          id="cash-received"
          v-model="received"
          type="number"
          inputmode="decimal"
          step="0.01"
          min="0"
          placeholder="0,00"
          class="cash-input"
        />
        <span class="cash-unit">€</span>
      </div>

      <!-- Résultat -->
      <template v-if="changeCents !== null">
        <div v-if="changeCents < 0" class="cash-missing">
          <v-icon size="18">mdi-alert-circle</v-icon>
          Il manque <strong>{{ toCurrency(Math.abs(changeCents) / 100) }}</strong>
        </div>

        <div v-else class="cash-result">
          <div class="cash-change-line">
            <span>À rendre</span>
            <span class="cash-change-amount">{{ toCurrency(changeCents / 100) }}</span>
          </div>

          <p v-if="changeCents === 0" class="cash-exact">
            <v-icon size="16">mdi-check-circle</v-icon>
            Compte juste, rien à rendre.
          </p>

          <template v-else>
            <!-- Compositions : la 1re est la plus simple ; les autres au clic -->
            <div class="comp-list">
              <div
                v-for="(comp, i) in displayedCompositions"
                :key="i"
                class="comp-row"
                :class="{ 'comp-best': i === 0 }"
              >
                <v-icon v-if="i === 0" size="16" color="#c99a00" class="comp-star">mdi-star</v-icon>
                <div class="chips">
                  <span v-for="(chip, j) in comp" :key="j" class="chip">
                    <span class="money" :class="'money-' + chip.kind">{{ chip.face }}</span>
                    <span class="mult">× {{ chip.count }}</span>
                  </span>
                </div>
              </div>
            </div>

            <!-- Voir / masquer toutes les compositions -->
            <button
              v-if="compositions.total > 1"
              type="button"
              class="cash-toggle"
              @click="showAllCompositions = !showAllCompositions"
            >
              <v-icon size="16">{{ showAllCompositions ? 'mdi-chevron-up' : 'mdi-chevron-down' }}</v-icon>
              {{ showAllCompositions
                ? 'Voir seulement la plus simple'
                : `Voir les ${compositions.total} façons de rendre` }}
            </button>

            <p v-else-if="compositions.total === null" class="cash-note">
              Montant élevé : seule la solution la plus simple est affichée.
            </p>

            <p v-if="showAllCompositions && compositions.truncated" class="cash-note">
              Affichage limité aux {{ compositions.list.length }} compositions les plus
              simples (sur {{ compositions.total }} au total).
            </p>
          </template>
        </div>
      </template>
    </div>

    <!-- Mode d'impression (affiché dès qu'il y a plus d'un article au total) -->
    <div v-if="totalQuantity > 1" class="print-mode-section">
      <p class="print-mode-label">
        <v-icon size="15">mdi-printer</v-icon>
        Mode d'impression
      </p>
      <div class="print-mode-toggle">
        <button
          :class="['print-mode-btn', { 'print-mode-active': printMode === 'global' }]"
          @click="printMode = 'global'"
        >
          <v-icon size="14">mdi-ticket-confirmation</v-icon>
          1 ticket pour tout
        </button>
        <button
          :class="['print-mode-btn', { 'print-mode-active': printMode === 'per-product' }]"
          @click="printMode = 'per-product'"
        >
          <v-icon size="14">mdi-ticket-multiple</v-icon>
          1 ticket / article
        </button>
      </div>
      <p v-if="printMode === 'per-product'" class="print-mode-hint">
        {{ totalQuantity }} tickets seront imprimés (1 par article, doublons compris).
      </p>
    </div>

    <!-- Valider : reste visible en bas du panier en caisse -->
    <div class="cart-footer">
    <button
      class="btn-success"
      style="margin-top: 1rem; display: flex; align-items: center; justify-content: center; gap: 0.5rem; padding: 0.8rem 1rem; font-size: 1rem"
      :disabled="items.length === 0 || busy"
      @click="doCheckout"
    >
      <v-icon size="20">mdi-check-bold</v-icon>
      {{ busy ? "Validation en cours…" : "Valider la commande" }}
      <span v-if="!busy && items.length" class="validate-total">{{ toCurrency(total) }}</span>
    </button>
    </div>
  </section>
</template>

<script setup>
import { computed, ref, watch } from "vue";
import { toCurrency } from "../utils/currency";
import { PAYMENTS } from "../utils/payment";
import { lineKeyOf } from "../stores/posStore";

const props = defineProps({
  items: { type: Array, default: () => [] },
  total: { type: Number, default: 0 },
  busy: { type: Boolean, default: false },
  // Affiche le bouton de saisie vocale (bêta).
  voice: { type: Boolean, default: false },
  // Fonctions choisies pour l'événement : mode de paiement, rendu de monnaie.
  payments: { type: Boolean, default: true },
  cashChange: { type: Boolean, default: true },
});

const emit = defineEmits(["remove", "checkout", "change-qty", "voice"]);

const printMode = ref("global");

/* ── Mode de paiement : espèces par défaut, remis à zéro après chaque vente ── */
const payment = ref("especes");
watch(
  () => props.items.length,
  (n) => {
    if (n === 0) payment.value = "especes";
  }
);

/* ── Rendu de monnaie ─────────────────────────────────────────────────────── */
const received = ref("");
const showAllCompositions = ref(false);

// Billets et pièces (valeur en centimes) avec un « type » pour la couleur.
// kind: bill = billet (vert), coin = pièce en euros (orange), cent = centimes (gris).
// face = ce qui est écrit DANS l'icône (billet ou pièce).
const UNITS = [
  { c: 5000, face: "50 €", kind: "bill" },
  { c: 2000, face: "20 €", kind: "bill" },
  { c: 1000, face: "10 €", kind: "bill" },
  { c: 500, face: "5 €", kind: "bill" },
  { c: 200, face: "2 €", kind: "coin" },
  { c: 100, face: "1 €", kind: "coin" },
  { c: 50, face: "50c", kind: "cent" },
  { c: 20, face: "20c", kind: "cent" },
  { c: 10, face: "10c", kind: "cent" },
  { c: 5, face: "5c", kind: "cent" },
  { c: 2, face: "2c", kind: "cent" },
  { c: 1, face: "1c", kind: "cent" },
];
const EURO_UNITS = UNITS.filter((u) => u.c >= 100);
const CENT_UNITS = UNITS.filter((u) => u.c < 100);

const MAX_EUROS_ENUM = 60; // au-delà, trop de combinaisons pour toutes les lister
const DISPLAY_CAP = 100; // nombre max de compositions affichées

const totalCents = computed(() => Math.round(Number(props.total) * 100));

// Montant à rendre en centimes ; null tant que rien n'est saisi.
const changeCents = computed(() => {
  if (received.value === "" || received.value === null) return null;
  const value = Number(received.value);
  if (Number.isNaN(value)) return null;
  return Math.round(value * 100) - totalCents.value;
});

// Décomposition « au plus juste » (le moins de pièces) sur un jeu d'unités.
function rowsFor(cents, units) {
  const rows = [];
  let rest = cents;
  for (const u of units) {
    const count = Math.floor(rest / u.c);
    if (count > 0) {
      rows.push({ count, face: u.face, kind: u.kind });
      rest -= count * u.c;
    }
  }
  return rows;
}

// Composition recommandée = le moins de billets/pièces, toutes coupures confondues.
const recommended = computed(() => {
  const c = changeCents.value;
  if (c === null || c <= 0) return [];
  return rowsFor(c, UNITS);
});

// Toutes les manières de faire `euros` (entier) avec billets + pièces de 1/2 €.
function euroCompositions(euros) {
  const results = [];
  const counts = new Array(EURO_UNITS.length).fill(0);
  const CAP = 20000; // garde-fou anti-blocage
  function rec(i, remainingCents) {
    if (results.length >= CAP) return;
    if (remainingCents === 0) {
      results.push(counts.slice());
      return;
    }
    if (i >= EURO_UNITS.length) return;
    const unit = EURO_UNITS[i].c;
    for (let n = Math.floor(remainingCents / unit); n >= 0; n--) {
      counts[i] = n;
      rec(i + 1, remainingCents - n * unit);
      if (results.length >= CAP) break;
    }
    counts[i] = 0;
  }
  rec(0, euros * 100);
  return results;
}

// { list: [ [{count,short,kind}, …], … ], total, truncated }
const compositions = computed(() => {
  const change = changeCents.value;
  if (change === null || change <= 0) return { list: [], total: 0, truncated: false };

  const euros = Math.floor(change / 100);
  const centsTail = rowsFor(change % 100, CENT_UNITS);

  // Montant trop élevé : on ne liste pas tout (illisible / trop lourd).
  if (euros > MAX_EUROS_ENUM) return { list: [], total: null, truncated: false };

  const combos =
    euros === 0
      ? [[]]
      : euroCompositions(euros).map((counts) =>
          counts
            .map((n, idx) =>
              n > 0 ? { count: n, face: EURO_UNITS[idx].face, kind: EURO_UNITS[idx].kind } : null
            )
            .filter(Boolean)
        );

  // Même « queue » de centimes ajoutée à chaque composition, puis tri du moins
  // au plus de pièces.
  let list = combos.map((euroRows) => euroRows.concat(centsTail));
  const pieceCount = (rows) => rows.reduce((s, r) => s + r.count, 0);
  list.sort((a, b) => pieceCount(a) - pieceCount(b));

  const total = list.length;
  const truncated = total > DISPLAY_CAP;
  if (truncated) list = list.slice(0, DISPLAY_CAP);

  return { list, total, truncated };
});

// Ce qu'on affiche : repliée -> la plus simple seulement ; dépliée -> toutes.
const displayedCompositions = computed(() => {
  if (showAllCompositions.value && compositions.value.list.length) {
    return compositions.value.list;
  }
  return recommended.value.length ? [recommended.value] : [];
});

// On efface la saisie quand le panier est vidé (après validation ou reset).
watch(
  () => props.total,
  (t) => {
    if (!t) {
      received.value = "";
      showAllCompositions.value = false;
    }
  }
);

// Quantité totale d'articles (somme des quantités), pas le nombre de lignes.
const totalQuantity = computed(() =>
  props.items.reduce((sum, item) => sum + Number(item.quantity || 0), 0)
);

// 1 seul article -> ticket global. Dès qu'il y en a plusieurs, on propose par
// défaut « 1 ticket / article » ; l'utilisateur peut ensuite choisir l'autre.
watch(totalQuantity, (n, old) => {
  if (n <= 1) printMode.value = "global";
  else if ((old ?? 0) <= 1) printMode.value = "per-product";
});

function onQtyInput(lineKey, quantity) {
  const parsed = Number(quantity);
  if (Number.isNaN(parsed)) return;
  emit("change-qty", lineKey, Math.max(1, parsed));
}

function doCheckout() {
  // Sans choix du paiement (désactivé) ou commande offerte : non précisé.
  emit("checkout", printMode.value, props.total > 0 && props.payments ? payment.value : null);
}
</script>

<style scoped>
.gift-badge {
  display: inline-flex;
  align-items: center;
  gap: 0.2rem;
  margin-left: 0.4rem;
  font-size: 0.72rem;
  font-weight: 700;
  color: #1971c2;
  background: #e7f1ff;
  border: 1px solid #a5c8f0;
  border-radius: 999px;
  padding: 0.1rem 0.45rem;
  vertical-align: middle;
}

.cart-footer {
  display: flex;
  flex-direction: column;
  background: var(--panel, #fff);
}
.validate-total {
  margin-left: 0.35rem;
  padding: 0.1rem 0.5rem;
  border-radius: 6px;
  background: rgba(255, 255, 255, 0.22);
  font-weight: 800;
}
.cart-total-block {
  display: flex;
  align-items: center;
  justify-content: space-between;
  border-top: 2px solid #000;
  margin-top: 0.5rem;
  padding-top: 0.85rem;
}

.cart-total-label {
  font-size: 1.1rem;
  font-weight: 700;
  color: #2e2e2e;
  display: flex;
  align-items: center;
}

.cart-total-amount {
  font-size: 2rem;
  font-weight: 800;
  letter-spacing: -0.01em;
  color: #000;
}

/* ── Mode de paiement ───────────────────────────────────────────────────── */
.pay-block { margin-top: 0.9rem; }
.pay-label {
  display: flex;
  align-items: center;
  gap: 0.35rem;
  margin: 0 0 0.4rem;
  font-weight: 700;
  font-size: 0.9rem;
  color: #444;
}
.pay-toggle {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 0.35rem;
}
.pay-btn {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 0.15rem;
  background: #fff;
  border: 1.5px solid #ced4da;
  color: #444;
  border-radius: 8px;
  padding: 0.45rem 0.2rem;
  font-size: 0.8rem;
  font-weight: 700;
}
.pay-btn.pay-active { background: #ebfbee; border-color: #2f9e44; color: #2b8a3e; }

/* ── Rendu de monnaie ───────────────────────────────────────────────────── */
.cash-block {
  margin-top: 1rem;
  padding: 0.9rem 1rem;
  background: #f8fafc;
  border: 1px solid #e3e8ef;
  border-radius: 10px;
}

.cash-label {
  display: flex;
  align-items: center;
  gap: 0.35rem;
  font-size: 0.82rem;
  font-weight: 700;
  color: #555;
  text-transform: uppercase;
  letter-spacing: 0.03em;
  margin-bottom: 0.5rem;
}

.cash-input-row {
  display: flex;
  align-items: center;
  gap: 0.5rem;
}

.cash-input {
  flex: 1;
  font-size: 1.25rem;
  font-weight: 700;
  text-align: right;
  padding: 0.55rem 0.7rem;
  min-height: 48px;
}

.cash-unit {
  font-size: 1.25rem;
  font-weight: 700;
  color: #555;
}

.cash-missing {
  display: flex;
  align-items: center;
  gap: 0.4rem;
  margin-top: 0.75rem;
  padding: 0.6rem 0.8rem;
  background: #fff0f1;
  border: 1px solid #f0a5ad;
  border-radius: 8px;
  color: #8e0018;
  font-weight: 600;
}

.cash-result {
  margin-top: 0.75rem;
}

.cash-change-line {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  padding-bottom: 0.5rem;
  border-bottom: 1px dashed #cbd5e1;
  font-size: 1.05rem;
  font-weight: 700;
  color: #333;
}

.cash-change-amount {
  font-size: 1.8rem;
  font-weight: 800;
  color: #1971c2;
}

.cash-exact {
  display: flex;
  align-items: center;
  gap: 0.4rem;
  margin: 0.6rem 0 0;
  font-weight: 600;
  color: #1d6f2c;
}

/* ── Compositions (pastilles) ───────────────────────────────────────────── */
.comp-list {
  margin-top: 0.7rem;
  display: flex;
  flex-direction: column;
  gap: 0.4rem;
  max-height: 320px;
  overflow-y: auto;
  padding-right: 0.15rem;
}

.comp-row {
  display: flex;
  align-items: center;
  gap: 0.55rem;
  padding: 0.5rem 0.6rem;
  background: #fff;
  border: 1px solid #e3e8ef;
  border-radius: 8px;
}

.comp-best {
  border-color: #f2c744;
  background: #fffdf3;
}

.comp-star {
  flex-shrink: 0;
}

.chips {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem 0.7rem;
  align-items: center;
}

.chip {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
}

/* Le « visage » : billet (rectangle) ou pièce (rond) avec sa valeur dedans. */
.money {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  font-weight: 800;
  line-height: 1;
  white-space: nowrap;
}

/* Billet = rectangle vert */
.money-bill {
  min-width: 42px;
  height: 26px;
  padding: 0 6px;
  border-radius: 4px;
  font-size: 0.8rem;
  background: #e6f4ea;
  border: 1.5px solid #2f9e44;
  color: #1d6f2c;
}

/* Pièce = rond ; euros en doré, centimes en gris */
.money-coin,
.money-cent {
  width: 30px;
  height: 30px;
  border-radius: 50%;
  font-size: 0.78rem;
}

.money-coin {
  background: #fbe7b8;
  border: 2px solid #d9a53a;
  color: #7a5300;
}

.money-cent {
  background: #eceff2;
  border: 2px solid #9aa4af;
  color: #45505b;
}

.mult {
  font-size: 0.95rem;
  font-weight: 800;
  color: #333;
}

.cash-toggle {
  display: flex;
  align-items: center;
  gap: 0.3rem;
  margin-top: 0.7rem;
  padding: 0.45rem 0.7rem;
  width: 100%;
  justify-content: center;
  font-size: 0.85rem;
  font-weight: 700;
  border: 1.5px dashed #1971c2;
  border-radius: 6px;
  background: #eef4fc;
  color: #155a9c;
  cursor: pointer;
  min-height: 40px;
}

.cash-toggle:hover {
  background: #e0ecfa;
}

.cash-note {
  margin: 0.5rem 0 0;
  font-size: 0.8rem;
  font-style: italic;
  color: #777;
}

/* ── Mode d'impression ──────────────────────────────────────────────────── */
.print-mode-section {
  margin-top: 1rem;
  padding: 0.75rem;
  background: #f8f8f8;
  border: 1px solid #e8e8e8;
  border-radius: 8px;
}

.print-mode-label {
  display: flex;
  align-items: center;
  gap: 0.35rem;
  font-size: 0.82rem;
  font-weight: 700;
  color: #555;
  margin: 0 0 0.5rem;
  text-transform: uppercase;
  letter-spacing: 0.04em;
}

.print-mode-toggle {
  display: flex;
  gap: 0.4rem;
}

.print-mode-hint {
  margin: 0.5rem 0 0;
  font-size: 0.78rem;
  color: #666;
  font-style: italic;
}

.print-mode-btn {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 0.35rem;
  padding: 0.5rem 0.6rem;
  font-size: 0.82rem;
  font-weight: 700;
  border: 1.5px solid #ccc;
  border-radius: 6px;
  background: #fff;
  color: #444;
  cursor: pointer;
  transition: background 0.12s, border-color 0.12s, color 0.12s;
  min-height: 36px;
}

.print-mode-btn:hover {
  background: #f0f0f0;
}

.print-mode-active {
  background: #f0fdf4 !important;
  border-color: #2f9e44 !important;
  color: #1d6f2c !important;
  box-shadow: 0 0 0 1.5px #2f9e44;
}

/* ── Mobile ─────────────────────────────────────────────────────────────── */
@media (max-width: 640px) {
  :deep(.table-card) td:last-child {
    justify-content: stretch;
  }

  :deep(.table-card) td:last-child button {
    width: 100%;
    justify-content: center;
    min-height: 44px;
  }

  :deep(.table-card) input[type="number"] {
    min-height: 44px;
    font-size: 1rem;
    text-align: center;
  }

  .print-mode-toggle {
    flex-direction: column;
  }

  .print-mode-btn {
    min-height: 44px;
    font-size: 0.9rem;
  }
}

/* ── Téléphone : une ligne compacte par article ──────────────────────────
   Nom, quantité, sous-total et corbeille sur la même ligne. */
@media (max-width: 640px) {
  .cart-table.table-card tr {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto auto auto;
    grid-template-areas: "name qty sub del";
    align-items: center;
    gap: 0.35rem 0.6rem;
    padding: 0.55rem 0.65rem;
    margin-bottom: 0.45rem;
  }
  .cart-table.table-card td {
    display: block;
    border: none;
    padding: 0;
  }
  .cart-table.table-card td::before {
    display: none;
  }
  .cart-table .cart-name { grid-area: name; font-size: 0.92rem; overflow-wrap: anywhere; line-height: 1.25; }
  .cart-table .cart-qty { grid-area: qty; }
  .cart-table .cart-qty input { width: 54px; min-height: 38px; padding: 0.3rem 0.5rem; }
  .cart-table .cart-unit { display: none !important; }
  .cart-table .cart-sub { grid-area: sub; text-align: right; font-size: 0.95rem; min-width: 3.6rem; }
  .cart-table .cart-remove { grid-area: del; }
  .cart-table .cart-remove button { padding: 0.45rem 0.6rem; min-height: 38px; }
  .cart-table .remove-label { display: none; }

  .cart-total-label { font-size: 1rem; }
  .cart-total-amount { font-size: 1.6rem; }
  .pay-btn { padding: 0.45rem 0.2rem; font-size: 0.82rem; min-width: 0; }
}
</style>
