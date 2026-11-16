<template>
  <v-card flat border class="pa-4">
    <v-card-title class="px-0 pt-0 pb-3" style="font-family: Manrope, sans-serif; font-size: 1.1rem; font-weight: 700">
      {{ mode === "create" ? "Nouveau produit" : "Modifier le produit" }}
    </v-card-title>

    <v-form @submit.prevent="submitForm" validate-on="submit">
      <v-row dense>
        <v-col cols="12">
          <v-text-field
            v-model.trim="form.name"
            label="Nom"
            variant="outlined"
            density="compact"
            :rules="nameRules"
            maxlength="120"
            required
          />
        </v-col>

        <v-col cols="6">
          <v-text-field
            v-model.number="form.price"
            label="Prix (€)"
            variant="outlined"
            density="compact"
            type="number"
            min="0.01"
            step="0.01"
            :rules="priceRules"
            required
          />
        </v-col>

        <v-col cols="6">
          <v-text-field
            v-model.number="form.stock_quantity"
            label="Stock"
            variant="outlined"
            density="compact"
            type="number"
            min="0"
            step="1"
            :rules="stockRules"
            required
          />
        </v-col>

        <v-col cols="12">
          <v-text-field
            v-model.trim="form.image_url"
            label="Image (URL)"
            variant="outlined"
            density="compact"
            placeholder="https://..."
            clearable
          />
        </v-col>

        <v-col cols="12">
          <div class="d-flex align-center gap-2 flex-wrap">
            <v-btn
              variant="outlined"
              color="secondary"
              size="small"
              prepend-icon="mdi-upload"
              :loading="uploading"
              @click="$refs.fileInput.click()"
            >
              {{ uploading ? "Envoi en cours…" : "Choisir une image locale" }}
            </v-btn>
            <span v-if="uploadError" class="text-error text-caption">{{ uploadError }}</span>
          </div>
          <input ref="fileInput" type="file" accept="image/*" class="d-none" @change="onFileChange" />
        </v-col>

        <v-col v-if="form.image_url" cols="12">
          <v-img
            :src="resolveImageUrl(form.image_url)"
            max-width="110"
            max-height="110"
            cover
            rounded="sm"
            class="mt-1 border"
          />
        </v-col>

        <v-col cols="12">
          <v-checkbox
            v-model="form.has_deposit"
            density="compact"
            hide-details
            color="primary"
          >
            <template #label>
              <span style="display:flex;align-items:center;gap:6px">
                <v-icon size="18" color="#c89500">mdi-cup</v-icon>
                Consigne&nbsp;? <span style="color:#888;font-size:0.85rem">(le vendeur en sera averti à l'ajout au panier)</span>
              </span>
            </template>
          </v-checkbox>
        </v-col>

        <v-col v-if="errorMessage" cols="12">
          <v-alert type="error" density="compact" variant="tonal" class="mt-1">
            {{ errorMessage }}
          </v-alert>
        </v-col>
      </v-row>

      <div class="d-flex gap-2 mt-3">
        <v-btn type="submit" variant="flat" color="primary" :disabled="uploading">
          {{ mode === "create" ? "Ajouter" : "Sauvegarder" }}
        </v-btn>
        <v-btn variant="outlined" color="secondary" type="button" @click="$emit('cancel')">
          Annuler
        </v-btn>
      </div>
    </v-form>
  </v-card>
</template>

<script setup>
import { reactive, ref, watch } from "vue";
import { imagesApi } from "../api/images";
import { resolveImageUrl } from "../utils/resolveUrl";

const props = defineProps({
  mode: { type: String, default: "create" },
  initialValue: {
    type: Object,
    default: () => ({ name: "", image_url: "", price: 1, stock_quantity: 0 }),
  },
  errorMessage: { type: String, default: "" },
});

const emit = defineEmits(["submit", "cancel"]);

const form = reactive({ name: "", image_url: "", price: 1, stock_quantity: 0, has_deposit: false });
const fileInput = ref(null);
const uploading = ref(false);
const uploadError = ref("");

const nameRules = [
  (v) => !!v || "Nom requis",
  (v) => (v && v.length >= 2) || "Minimum 2 caractères",
];
const priceRules = [(v) => Number(v) > 0 || "Prix doit être > 0"];
const stockRules = [(v) => Number(v) >= 0 || "Stock ne peut pas être négatif"];

watch(
  () => props.initialValue,
  (value) => {
    form.name = value.name || "";
    form.image_url = value.image_url || "";
    form.price = Number(value.price ?? 1);
    form.stock_quantity = Number(value.stock_quantity ?? 0);
    form.has_deposit = Boolean(value.has_deposit);
  },
  { immediate: true, deep: true }
);


async function onFileChange(event) {
  const file = event.target.files?.[0];
  if (!file) return;

  uploading.value = true;
  uploadError.value = "";

  try {
    const url = await imagesApi.upload(file);
    form.image_url = url;
  } catch (err) {
    uploadError.value = err?.response?.data?.detail || "Erreur lors de l'envoi de l'image.";
  } finally {
    uploading.value = false;
    if (fileInput.value) fileInput.value.value = "";
  }
}

function submitForm() {
  if (!form.name || form.name.length < 2) return;
  if (Number(form.price) <= 0) return;
  if (Number(form.stock_quantity) < 0) return;

  emit("submit", {
    name: form.name,
    image_url: form.image_url || null,
    price: Number(form.price),
    stock_quantity: Number(form.stock_quantity),
    has_deposit: form.has_deposit,
  });
}
</script>
