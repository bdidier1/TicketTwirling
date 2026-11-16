import { http } from "./http";

export const salesApi = {
  checkout(payload) {
    return http.post("/sales/checkout", payload);
  },
  history(eventId) {
    return http.get("/sales/history", { params: eventId ? { event_id: eventId } : {} });
  },
  getById(id) {
    return http.get(`/sales/${id}`);
  },
  remove(id) {
    return http.delete(`/sales/${id}`);
  },
};
