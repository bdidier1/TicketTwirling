import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";
import vuetify from "vite-plugin-vuetify";
import mdiIcons from "./build/mdiIcons.js";

// Le front et l'API passent par le MÊME port (5173). Vite redirige en interne
// /api et /uploads vers le backend (port 8000). Avantage : depuis un téléphone,
// un seul port est à joindre → plus de souci de pare-feu sur le port 8000.
const proxy = {
  "/api": { target: "http://localhost:8000", changeOrigin: true },
  "/uploads": { target: "http://localhost:8000", changeOrigin: true },
};

export default defineConfig({
  // autoImport : n'inclut que les composants Vuetify utilisés (interface plus légère).
  // mdiIcons : n'inclut que les icônes utilisées (au lieu de la police complète).
  plugins: [vue(), vuetify({ autoImport: true }), mdiIcons(new URL("./src", import.meta.url).pathname.replace(/^\/([A-Z]:)/, "$1"))],
  server: {
    port: 5173,
    host: true, // écoute sur le réseau local (équivaut à --host)
    proxy,
  },
  preview: {
    port: 5173,
    host: true,
    proxy,
  },
});
