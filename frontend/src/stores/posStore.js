import { defineStore } from "pinia";
import { useEventStore } from "./eventStore";

// Clé unique d'une ligne de panier : un même produit peut apparaître deux fois
// (une ligne payante et une ligne « offerte »), d'où le préfixe g/p.
export function lineKeyOf(item) {
  return `${item.free ? "g" : "p"}:${item.productId}`;
}

// Chaque événement a son propre panier : changer d'événement ne mélange pas
// les produits, et on retrouve le panier en revenant sur un événement.
export const usePosStore = defineStore("pos", {
  state: () => ({
    cartsByEvent: {},
  }),
  getters: {
    currentKey() {
      const eventStore = useEventStore();
      return String(eventStore.currentEventId ?? "none");
    },
    cart(state) {
      return state.cartsByEvent[this.currentKey] || [];
    },
    cartTotal() {
      return this.cart.reduce((sum, item) => sum + Number(item.lineTotal), 0);
    },
  },
  actions: {
    _ensureCart() {
      const key = this.currentKey;
      if (!this.cartsByEvent[key]) this.cartsByEvent[key] = [];
      return this.cartsByEvent[key];
    },
    // options.free = true : ajoute une ligne « offerte » (prix 0 €), distincte
    // d'une éventuelle ligne payante du même produit.
    addToCart(product, { free = false } = {}) {
      const cart = this._ensureCart();
      const unitPrice = free ? 0 : Number(product.price);
      const existing = cart.find(
        (item) => item.productId === product.id && !!item.free === free
      );
      if (existing) {
        existing.quantity += 1;
        existing.lineTotal = existing.quantity * Number(existing.unitPrice);
        return;
      }
      cart.push({
        productId: product.id,
        name: product.name,
        quantity: 1,
        unitPrice,
        lineTotal: unitPrice,
        free,
      });
    },
    // Retire TOUTES les lignes d'un produit (utilisé quand le produit est
    // supprimé du catalogue ou n'existe plus).
    removeFromCart(productId) {
      const key = this.currentKey;
      if (!this.cartsByEvent[key]) return;
      this.cartsByEvent[key] = this.cartsByEvent[key].filter(
        (item) => item.productId !== productId
      );
    },
    // Retire UNE ligne précise (bouton « Retirer » du panier).
    removeLine(lineKey) {
      const key = this.currentKey;
      if (!this.cartsByEvent[key]) return;
      this.cartsByEvent[key] = this.cartsByEvent[key].filter(
        (item) => lineKeyOf(item) !== lineKey
      );
    },
    // Purge le panier des produits qui n'existent plus dans le catalogue
    // (supprimés ici ou depuis un autre appareil). `validProductIds` = ids
    // des produits encore disponibles pour l'événement courant.
    pruneCart(validProductIds) {
      const key = this.currentKey;
      const cart = this.cartsByEvent[key];
      if (!cart || cart.length === 0) return;
      const valid = new Set(validProductIds);
      const kept = cart.filter((item) => valid.has(item.productId));
      // On ne réassigne (et ne déclenche un rendu) que si quelque chose a changé.
      if (kept.length !== cart.length) this.cartsByEvent[key] = kept;
    },
    changeQuantity(lineKey, quantity) {
      const cart = this._ensureCart();
      const row = cart.find((item) => lineKeyOf(item) === lineKey);
      if (!row) return;
      row.quantity = Math.max(1, Number(quantity));
      row.lineTotal = row.quantity * Number(row.unitPrice);
    },
    clearCart() {
      this.cartsByEvent[this.currentKey] = [];
    },
    reset() {
      this.cartsByEvent = {};
    },
  },
});
