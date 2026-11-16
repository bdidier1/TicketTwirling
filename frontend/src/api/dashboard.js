import { http } from "./http";

export const dashboardApi = {
  overview(eventId, start, end) {
    const params = {};
    if (eventId) params.event_id = eventId;
    if (start) params.start = start;
    if (end) params.end = end;
    return http.get("/dashboard/revenue", { params });
  },
};
