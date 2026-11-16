import { http } from "./http";

export const systemApi = {
  access(port) {
    return http.get("/system/access", { params: { port } });
  },
};
