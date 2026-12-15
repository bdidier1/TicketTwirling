<template>
  <section class="panel">
    <h2 style="display:flex;align-items:center;gap:0.5rem">
      <v-icon size="22">mdi-package-variant-closed</v-icon>
      Liste des produits
      <span style="font-size:0.78rem;font-weight:500;color:#888;margin-left:4px">(du plus vendu au moins vendu)</span>
    </h2>
    <div class="table-scroll">
    <table class="table-card">
      <thead>
        <tr>
          <th>Image</th>
          <th>Nom</th>
          <th>Prix</th>
          <th>Stock</th>
          <th>Ventes</th>
          <th>Actions</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="product in products" :key="product.id">
          <td data-label="Image">
            <img
              v-if="product.image_url"
              :src="resolveImageUrl(product.image_url)"
              :alt="`Image ${product.name}`"
              style="width: 44px; height: 44px; object-fit: cover; border-radius: 6px"
            />
            <span v-else style="color:#aaa;font-size:0.8rem">Aucune</span>
          </td>
          <td data-label="Nom" style="font-weight:600">{{ product.name }}</td>
          <td data-label="Prix">{{ toCurrency(product.price) }}</td>
          <td data-label="Stock">{{ product.stock_quantity }}</td>
          <td data-label="Ventes">{{ product.sold_quantity || 0 }}</td>
          <td>
            <button class="secondary" style="display:flex;align-items:center;gap:0.3rem" @click="$emit('stats', product.id)">
              <v-icon size="14">mdi-chart-line</v-icon>Stats
            </button>
            <button class="btn-warning" style="display:flex;align-items:center;gap:0.3rem" @click="$emit('edit', product)">
              <v-icon size="14">mdi-pencil</v-icon>Modifier
            </button>
            <button class="btn-danger" style="display:flex;align-items:center;gap:0.3rem" @click="$emit('delete', product.id)">
              <v-icon size="14">mdi-trash-can</v-icon>Supprimer
            </button>
            <button class="btn-success" style="display:flex;align-items:center;gap:0.3rem" @click="$emit('add', product)">
              <v-icon size="14">mdi-cart-plus</v-icon>Panier
            </button>
          </td>
        </tr>
      </tbody>
    </table>
    </div>
  </section>
</template>

<script setup>
import { toCurrency } from "../utils/currency";
import { resolveImageUrl } from "../utils/resolveUrl";

defineProps({
  products: {
    type: Array,
    default: () => [],
  },
});

defineEmits(["edit", "delete", "add", "stats"]);
</script>
