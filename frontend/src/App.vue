<template>
  <v-app>
    <!-- Page de connexion : plein écran, sans barre de navigation -->
    <RouterView v-if="isLoginPage" />

    <div v-else class="layout">
      <header class="topbar">
        <div class="brand-left">
          <img src="./assets/twirling-logo.png" alt="Logo Twirling Club Belfortain" class="brand-logo" />
          <div>
            <h1>Twirling Club Belfortain</h1>
            <p class="brand-subtitle">Point de Vente</p>
          </div>
        </div>

        <button class="burger-btn" :aria-expanded="menuOpen" aria-label="Menu" @click="menuOpen = !menuOpen">
          <v-icon size="24">{{ menuOpen ? 'mdi-close' : 'mdi-menu' }}</v-icon>
        </button>

        <nav class="main-nav" :class="{ 'nav-open': menuOpen }">
          <RouterLink to="/checkout" class="nav-caisse-link" @click="menuOpen = false">
            <span v-if="cartCount > 0" class="cart-badge">{{ cartCount }}</span>
            Caisse
          </RouterLink>
          <RouterLink to="/orders" @click="menuOpen = false">Historique</RouterLink>
          <RouterLink v-if="statsOn" to="/dashboard" @click="menuOpen = false">Tableau de bord</RouterLink>

          <!-- Sélecteur d'événement (à gauche de Paramètres) -->
          <!-- À chaque ouverture : liste et nombre de produits à jour. -->
          <v-menu location="bottom end" @update:model-value="(open) => open && eventStore.load().catch(() => {})">
            <template #activator="{ props }">
              <button v-bind="props" class="nav-event-btn" :class="{ 'ml-auto-desktop': true }">
                <v-icon size="16">mdi-calendar-star</v-icon>
                <span class="nav-event-name">{{ eventStore.currentEvent?.name || 'Aucun événement' }}</span>
                <v-icon size="16">mdi-chevron-down</v-icon>
              </button>
            </template>
            <v-list density="compact" min-width="220">
              <v-list-subheader>Choisir un événement</v-list-subheader>
              <v-list-item
                v-for="ev in eventStore.events"
                :key="ev.id"
                :active="ev.id === eventStore.currentEventId"
                @click="selectEvent(ev.id)"
              >
                <template #prepend>
                  <v-icon size="18">{{ ev.id === eventStore.currentEventId ? 'mdi-check-circle' : 'mdi-calendar' }}</v-icon>
                </template>
                <v-list-item-title>{{ ev.name }}</v-list-item-title>
                <v-list-item-subtitle>{{ ev.products_count }} produit(s)</v-list-item-subtitle>
              </v-list-item>
              <v-list-item v-if="eventStore.events.length === 0" disabled>
                <v-list-item-title>Aucun événement</v-list-item-title>
              </v-list-item>
              <v-divider />
              <v-list-item to="/settings#events" @click="menuOpen = false">
                <template #prepend><v-icon size="18">mdi-cog</v-icon></template>
                <v-list-item-title>Gérer les événements</v-list-item-title>
              </v-list-item>
            </v-list>
          </v-menu>

          <RouterLink to="/settings" class="nav-settings-link" title="Paramètres" @click="menuOpen = false">
            <v-icon size="18" style="vertical-align: middle; margin-right: 2px">mdi-cog</v-icon>
            Paramètres
          </RouterLink>

          <button class="nav-logout-btn" title="Déconnexion" @click="logout">
            <v-icon size="18">mdi-logout</v-icon>
            <span class="nav-logout-label">{{ auth.username }}</span>
          </button>
        </nav>
      </header>

      <div v-if="menuOpen" class="nav-overlay" @click="menuOpen = false" />

      <main>
        <RouterView />
      </main>
    </div>
  </v-app>
</template>

<script setup>
import { computed, onMounted, ref, watch } from "vue";
import { RouterLink, RouterView, useRoute, useRouter } from "vue-router";
import { usePosStore } from "./stores/posStore";
import { useAuthStore } from "./stores/authStore";
import { useEventStore } from "./stores/eventStore";
import { usePrinterStore } from "./stores/printerStore";
import { changeTick, startLiveSync } from "./utils/liveSync";
import { eventOption } from "./utils/eventOptions";

const store = usePosStore();
const auth = useAuthStore();
const eventStore = useEventStore();
const printerStore = usePrinterStore();
const route = useRoute();
const router = useRouter();

// Statistiques désactivées pour l'événement : plus de lien, et retour à la caisse.
const statsOn = computed(() => eventOption(eventStore.currentEvent, "stats"));
watch(statsOn, (on) => {
  if (!on && ["dashboard", "product-stats"].includes(route.name)) router.replace("/checkout");
});
const menuOpen = ref(false);

const isLoginPage = computed(() => route.meta.public === true);

const cartCount = computed(() =>
  store.cart.reduce((total, item) => total + Number(item.quantity || 0), 0)
);

function selectEvent(id) {
  eventStore.setCurrent(id);
  menuOpen.value = false;
}

function logout() {
  auth.logout();
  // On vide toutes les données du compte précédent (boutique, panier, imprimante).
  printerStore.reset();
  eventStore.reset();
  store.reset();
  router.replace("/login");
}

// Charge les données du compte quand on est connecté (événements + config imprimante).
async function loadEventsIfAuthenticated() {
  if (auth.isAuthenticated) {
    try {
      if (!eventStore.loaded) await eventStore.load();
      if (!printerStore.loaded) await printerStore.load();
    } catch {
      /* géré par l'intercepteur 401 */
    }
  }
}

watch(() => auth.isAuthenticated, loadEventsIfAuthenticated);

// Mise à jour en direct : événements (nom, nombre de produits…) modifiés ailleurs.
startLiveSync();
watch(changeTick, () => {
  if (auth.isAuthenticated && eventStore.loaded) eventStore.load().catch(() => {});
});

onMounted(async () => {
  if (auth.isAuthenticated) {
    await auth.verify();
    await loadEventsIfAuthenticated();
  }
});
</script>
