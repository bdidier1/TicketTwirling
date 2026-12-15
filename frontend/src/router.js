import { createRouter, createWebHistory } from "vue-router";

import CheckoutView from "./views/CheckoutView.vue";
import DashboardView from "./views/DashboardView.vue";
import OrdersHistoryView from "./views/OrdersHistoryView.vue";
import ProductStatsView from "./views/ProductStatsView.vue";
import SettingsView from "./views/SettingsView.vue";
import LoginView from "./views/LoginView.vue";
import RegisterView from "./views/RegisterView.vue";
import { useAuthStore } from "./stores/authStore";
import { useEventStore } from "./stores/eventStore";
import { eventOption } from "./utils/eventOptions";

const routes = [
  { path: "/login", name: "login", component: LoginView, meta: { public: true } },
  { path: "/register", name: "register", component: RegisterView, meta: { public: true } },
  { path: "/", redirect: "/checkout" },
  { path: "/checkout", name: "checkout", component: CheckoutView },
  { path: "/orders", name: "orders", component: OrdersHistoryView },
  { path: "/dashboard", name: "dashboard", component: DashboardView, meta: { stats: true } },
  { path: "/products/:id/stats", name: "product-stats", component: ProductStatsView, meta: { stats: true } },
  { path: "/settings", name: "settings", component: SettingsView },
];

const router = createRouter({
  history: createWebHistory(),
  routes,
  scrollBehavior(to, from, savedPosition) {
    if (savedPosition) return savedPosition;
    if (to.hash) return { el: to.hash, behavior: "smooth" };
    return { top: 0, left: 0, behavior: "smooth" };
  },
});

// Garde globale : toute page non publique exige une session valide.
router.beforeEach((to) => {
  const auth = useAuthStore();
  if (to.meta.public) {
    if ((to.name === "login" || to.name === "register") && auth.isAuthenticated) {
      return { path: "/checkout" };
    }
    return true;
  }
  if (!auth.isAuthenticated) {
    return { path: "/login", query: { redirect: to.fullPath } };
  }
  // Statistiques désactivées dans les réglages de l'événement.
  if (to.meta.stats && !eventOption(useEventStore().currentEvent, "stats")) {
    return { path: "/checkout" };
  }
  return true;
});

export default router;
