<template>
  <div class="stack">
    <section class="panel">
      <div class="top-actions">
        <button @click="toggleCreateSection">
          {{ showCreateSection ? 'Fermer' : 'Ajouter un produit' }}
        </button>
      </div>

      <ProductForm
        v-if="showCreateSection || editingProduct"
        :mode="editingProduct ? 'update' : 'create'"
        :initial-value="editingProduct || defaultForm"
        :error-message="errorMessage"
        @submit="onSubmit"
        @cancel="resetForm"
      />
    </section>

    <ProductTable
      :products="products"
      @edit="startEdit"
      @delete="deleteProduct"
      @add="addToCart"
      @stats="openStats"
    />
  </div>
</template>

<script setup>
import { onMounted, ref } from "vue";
import { onLiveChange } from "../utils/liveSync";
import { useRouter } from "vue-router";

import ProductForm from "../components/ProductForm.vue";
import ProductTable from "../components/ProductTable.vue";
import { productsApi } from "../api/products";
import { usePosStore } from "../stores/posStore";

const store = usePosStore();
const router = useRouter();

const products = ref([]);
const errorMessage = ref("");
const showCreateSection = ref(false);
const editingProduct = ref(null);
const defaultForm = {
  name: "",
  image_url: "",
  price: 1,
  stock_quantity: 0
};

async function loadProducts() {
  const { data } = await productsApi.list();
  products.value = data;
}

function addToCart(product) {
  if (product.stock_quantity <= 0) {
    errorMessage.value = "Stock vide pour ce produit.";
    return;
  }
  store.addToCart(product);
  errorMessage.value = "";
}

function startEdit(product) {
  editingProduct.value = { ...product };
  showCreateSection.value = true;
}

function openStats(productId) {
  router.push({ name: "product-stats", params: { id: productId } });
}

function resetForm() {
  editingProduct.value = null;
  showCreateSection.value = false;
  errorMessage.value = "";
}

function toggleCreateSection() {
  showCreateSection.value = !showCreateSection.value;
  if (!showCreateSection.value) {
    editingProduct.value = null;
  }
}

async function onSubmit(form) {
  errorMessage.value = "";
  try {
    if (editingProduct.value) {
      if (!confirm("Confirmer la modification de ce produit ?")) return;
      await productsApi.update(editingProduct.value.id, form);
    } else {
      await productsApi.create(form);
    }
    await loadProducts();
    resetForm();
  } catch (error) {
    errorMessage.value = error?.response?.data?.detail || "Erreur lors de l'enregistrement.";
  }
}

async function deleteProduct(id) {
  if (!confirm("Confirmer la suppression de ce produit ?")) return;
  try {
    await productsApi.remove(id);
    await loadProducts();
  } catch (error) {
    errorMessage.value = error?.response?.data?.detail || "Suppression impossible.";
  }
}

onMounted(loadProducts);
onLiveChange(loadProducts);
</script>
