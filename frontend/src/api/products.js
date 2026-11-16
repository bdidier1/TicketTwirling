import { http } from "./http";

export const productsApi = {
  list(eventId) {
    return http.get("/products", { params: eventId ? { event_id: eventId } : {} });
  },
  stats(id) {
    return http.get(`/products/${id}/stats`);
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
