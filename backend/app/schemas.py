from datetime import datetime
from decimal import Decimal

from pydantic import BaseModel, ConfigDict, Field, field_validator


# --- Authentification -------------------------------------------------------


class LoginRequest(BaseModel):
    username: str = Field(min_length=1, max_length=60)
    password: str = Field(min_length=1, max_length=200)


class RegisterRequest(BaseModel):
    username: str = Field(min_length=3, max_length=60)
    password: str = Field(min_length=4, max_length=200)


class ChangePasswordRequest(BaseModel):
    old_password: str = Field(min_length=1, max_length=200)
    new_password: str = Field(min_length=4, max_length=200)


class TokenResponse(BaseModel):
    access_token: str
    token_type: str = "bearer"
    username: str
    role: str = "admin"


class UserRead(BaseModel):
    username: str
    role: str = "admin"


# --- Gestion des caissiers (par un admin) -----------------------------------


class CashierCreate(BaseModel):
    username: str = Field(min_length=3, max_length=60)
    password: str = Field(min_length=4, max_length=200)


class CashierUpdate(BaseModel):
    username: str | None = Field(default=None, min_length=3, max_length=60)
    password: str | None = Field(default=None, min_length=4, max_length=200)


class CashierRead(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    username: str
    role: str
    created_at: datetime


# --- Journaux d'impression --------------------------------------------------


class PrintLogRead(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    created_at: datetime
    username: str
    sale_id: int | None = None
    event_id: int | None = None
    action: str
    mode: str | None = None
    printer_name: str | None = None
    status: str
    detail: str | None = None


# --- Evenements -------------------------------------------------------------


class EventBase(BaseModel):
    name: str = Field(min_length=2, max_length=120)
    logo_url: str | None = Field(default=None, max_length=2_000_000)
    ticket_header_text: str | None = Field(default=None, max_length=2_000)
    is_active: bool = True

    @field_validator("name")
    @classmethod
    def normalize_event_name(cls, value: str) -> str:
        value = value.strip()
        if not value:
            raise ValueError("Le nom de l'evenement ne peut pas etre vide.")
        return value


class EventCreate(EventBase):
    pass


class EventUpdate(BaseModel):
    name: str | None = Field(default=None, min_length=2, max_length=120)
    logo_url: str | None = Field(default=None, max_length=2_000_000)
    ticket_header_text: str | None = Field(default=None, max_length=2_000)
    is_active: bool | None = None


class EventRead(EventBase):
    model_config = ConfigDict(from_attributes=True)

    id: int
    created_at: datetime
    products_count: int = 0


# --- Produits ---------------------------------------------------------------


class ProductBase(BaseModel):
    # Validation stricte des donnees pour bloquer les valeurs invalides.
    name: str = Field(min_length=2, max_length=120)
    image_url: str | None = Field(default=None, max_length=2_000_000)
    price: Decimal = Field(gt=Decimal("0"), max_digits=10, decimal_places=2)
    stock_quantity: int = Field(ge=0, le=1_000_000)
    is_active: bool = True
    has_deposit: bool = False

    @field_validator("name")
    @classmethod
    def normalize_name(cls, value: str) -> str:
        value = value.strip()
        if not value:
            raise ValueError("Le nom du produit ne peut pas etre vide.")
        return value


class ProductCreate(ProductBase):
    event_id: int = Field(gt=0)


class ProductUpdate(BaseModel):
    name: str | None = Field(default=None, min_length=2, max_length=120)
    image_url: str | None = Field(default=None, max_length=2_000_000)
    price: Decimal | None = Field(default=None, gt=Decimal("0"), max_digits=10, decimal_places=2)
    stock_quantity: int | None = Field(default=None, ge=0, le=1_000_000)
    is_active: bool | None = None
    has_deposit: bool | None = None

    @field_validator("name")
    @classmethod
    def normalize_optional_name(cls, value: str | None) -> str | None:
        if value is None:
            return None
        clean = value.strip()
        if not clean:
            raise ValueError("Le nom du produit ne peut pas etre vide.")
        return clean


class ProductRead(ProductBase):
    model_config = ConfigDict(from_attributes=True)

    id: int
    event_id: int | None = None
    created_at: datetime
    sold_quantity: int = 0


class CheckoutItem(BaseModel):
    product_id: int = Field(gt=0)
    quantity: int = Field(gt=0, le=10000)
    # True = produit offert : décompté du stock mais facturé 0 €.
    free: bool = False


class CheckoutRequest(BaseModel):
    event_id: int = Field(gt=0)
    items: list[CheckoutItem] = Field(min_length=1, max_length=100)


class SaleItemRead(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    product_id: int | None = None
    product_name: str | None = None
    quantity: int
    unit_price: Decimal
    line_total: Decimal


class SaleRead(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    id: int
    total_amount: Decimal
    created_at: datetime
    printed_at: datetime | None = None
    items: list[SaleItemRead]


class DashboardSummary(BaseModel):
    total_revenue: Decimal
    total_orders: int
    average_ticket: Decimal


class HourPoint(BaseModel):
    hour: int
    orders: int
    revenue: Decimal


class ProductRevenuePoint(BaseModel):
    product_name: str
    quantity: int
    revenue: Decimal


class RevenuePoint(BaseModel):
    day: str
    revenue: Decimal


class DashboardResponse(BaseModel):
    summary: DashboardSummary
    revenue_by_day: list[RevenuePoint]
    sales_by_hour: list[HourPoint]
    products_by_quantity: list[ProductRevenuePoint]


class ProductStatsSummary(BaseModel):
    total_units_sold: int
    total_revenue: Decimal
    total_orders: int


class ProductStatsPoint(BaseModel):
    day: str
    units_sold: int
    revenue: Decimal


class ProductStatsResponse(BaseModel):
    product_id: int
    product_name: str
    summary: ProductStatsSummary
    sales_by_day: list[ProductStatsPoint]


class OrderHistoryItem(BaseModel):
    id: int
    created_at: datetime
    printed_at: datetime | None = None
    total_amount: Decimal
    items_count: int


class AccessInfo(BaseModel):
    ip: str
    url: str
    qr_png: str  # image PNG en data URI (base64)


class PrinterInfo(BaseModel):
    name: str
    is_default: bool = False
    offline: bool = False
    status: str = "inconnu"


class PrinterConfig(BaseModel):
    model_config = ConfigDict(from_attributes=True)

    printer_name: str | None = None
    auto_print: bool = False
    connection_mode: str = "usb"
    printer_ip: str | None = None
    printer_port: str | None = None
    device_id: str | None = None


class PrinterTestRequest(BaseModel):
    printer_name: str = Field(min_length=1, max_length=255)


class PrintSaleRequest(BaseModel):
    sale_id: int = Field(gt=0)
    printer_name: str = Field(min_length=1, max_length=255)
    mode: str = "single"  # "single", "per-product" ou "item"
    product_id: int | None = None  # pour réimprimer un seul article (mode "item")
    is_reprint: bool = False  # journalisé comme réimpression


class PrintSaleResponse(BaseModel):
    status: str  # "printed" | "queued" | "error"
    confirmed: bool
    queued_jobs: int
    message: str


class TicketPrintRequest(BaseModel):
    sale_id: int = Field(gt=0)


class TicketPrintResponse(BaseModel):
    sale_id: int
    raw_text: str
    epson_epos_script: str
    ticket_html: str
