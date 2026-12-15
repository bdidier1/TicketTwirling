<template>
  <!-- Bouton « Exporter » : Excel, CSV ou PDF des ventes affichées. -->
  <v-menu location="bottom end">
    <template #activator="{ props: menu }">
      <button v-bind="menu" class="secondary export-btn" :disabled="busy">
        <v-icon size="16">{{ busy ? 'mdi-loading mdi-spin' : 'mdi-download' }}</v-icon>
        Exporter
        <v-icon size="14">mdi-chevron-down</v-icon>
      </button>
    </template>
    <div class="export-menu">
      <button v-for="f in FORMATS" :key="f.id" class="export-item" @click="run(f.id)">
        <v-icon size="20" :color="f.color">{{ f.icon }}</v-icon>
        <span>
          <strong>{{ f.label }}</strong>
          <small>{{ f.hint }}</small>
        </span>
      </button>
    </div>
  </v-menu>
  <small v-if="error" class="export-error">{{ error }}</small>
</template>

<script setup>
import { ref } from "vue";
import { exportSales } from "../utils/exporter";

const props = defineProps({
  // Fonction qui renvoie les ventes à exporter (réponse de /api/export).
  load: { type: Function, required: true },
  periodLabel: { type: String, default: "" },
});

const FORMATS = [
  { id: "xlsx", label: "Excel (.xlsx)", hint: "Résumé, commandes, articles, produits", icon: "mdi-microsoft-excel", color: "#1d6f42" },
  { id: "csv", label: "CSV", hint: "Une ligne par article, pour tout tableur", icon: "mdi-file-delimited-outline", color: "#1c7ed6" },
  { id: "pdf", label: "PDF / impression", hint: "Rapport à enregistrer ou imprimer", icon: "mdi-file-pdf-box", color: "#c92a2a" },
];

const busy = ref(false);
const error = ref("");

async function run(format) {
  busy.value = true;
  error.value = "";
  try {
    const data = await props.load();
    exportSales(data, format, props.periodLabel);
  } catch (err) {
    error.value = err?.response?.data?.detail || "Export impossible.";
  } finally {
    busy.value = false;
  }
}
</script>

<style scoped>
.export-btn { display: inline-flex; align-items: center; gap: 0.4rem; white-space: nowrap; }
.export-menu {
  background: #fff;
  border: 1px solid var(--border);
  border-radius: 10px;
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.12);
  padding: 0.35rem;
  min-width: 280px;
}
.export-item {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  width: 100%;
  background: none;
  border: none;
  color: #222;
  text-align: left;
  padding: 0.6rem 0.7rem;
  border-radius: 8px;
}
.export-item:hover { background: #f1f3f5; }
.export-item span { display: flex; flex-direction: column; }
.export-item small { color: #777; font-weight: 400; font-size: 0.8rem; }
.export-error { color: #b00020; display: block; margin-top: 0.3rem; }
</style>
