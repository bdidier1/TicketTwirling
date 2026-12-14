import { http } from "./http";

// Saisie vocale (bêta) : l'analyse peut prendre quelques secondes.
const LONG = { timeout: 45000 };

export const voiceApi = {
  status() {
    return http.get("/voice/status");
  },
  saveKey(key) {
    return http.put("/voice/key", { key });
  },
  products(payload) {
    return http.post("/voice/products", payload, LONG);
  },
  // Enregistre tout l'aperçu d'un coup (création ou complément des produits).
  applyProducts(payload) {
    return http.post("/voice/products/apply", payload);
  },
  cart(payload) {
    return http.post("/voice/cart", payload, LONG);
  },
};
