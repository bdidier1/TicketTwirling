import { http } from "./http";

export const productsApi = {
  list(eventId) {
    return http.get("/products", { params: eventId ? { event_id: eventId } : {} });
  },
  // Statistiques détaillées d'un produit sur une période (heure locale).
  stats(id, start, end) {
    const params = {};
    if (start) params.start = start;
    if (end) params.end = end;
    return http.get(`/products/${id}/stats`, { params });
  },
  create(payload) {
    return http.post("/products", payload);
  },
  update(id, payload) {
    return http.put(`/products/${id}`, payload);
  },
  remove(id) {
    return http.delete(`/products/${id}`);
  },
};
