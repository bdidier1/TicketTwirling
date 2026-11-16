import { http } from "./http";

export const printerApi = {
  ticket(saleId) {
    return http.post("/printer/ticket", { sale_id: saleId });
  },
  listPrinters() {
    return http.get("/printer/printers");
  },
  getConfig() {
    return http.get("/printer/config");
  },
  saveConfig(config) {
    return http.put("/printer/config", config);
  },
  test(printerName) {
    return http.post("/printer/test", { printer_name: printerName });
  },
  printSale(saleId, printerName, mode, productId = null, isReprint = false) {
    return http.post("/printer/print-sale", {
      sale_id: saleId,
      printer_name: printerName,
      mode,
      product_id: productId,
      is_reprint: isReprint,
    });
  },
};
