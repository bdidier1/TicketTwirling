import { http } from "./http";

export const eventsApi = {
  list() {
    return http.get("/events");
  },
  create(payload) {
    return http.post("/events", payload);
  },
  update(id, payload) {
    return http.put(`/events/${id}`, payload);
  },
  remove(id) {
    return http.delete(`/events/${id}`);
  },
  // Copie les produits d'un autre événement (mode « add » ou « replace »).
  copyProducts(id, payload) {
    return http.post(`/events/${id}/copy-products`, payload);
  },
};
