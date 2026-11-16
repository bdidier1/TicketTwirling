# Twirling Club Belfortain - POS Web

Application web de point de vente simple, securisee et documentee.

## Fonctionnalites incluses

- Gestion des produits (CRUD)
- Gestion des produits avec image, tri du plus vendu au moins vendu, et page statistiques produit
- Interface de caisse (panier + validation commande)
- Mise a jour de stock a la validation
- Commandes passees (historique, horodatage, reimpression)
- Tableau de bord complet (CA, commandes, ticket moyen, ventes par heure, ventes par produit)
- Impression ticket format thermique 80mm avec logo du club

## 1) Demarrage backend

```powershell
cd backend
python -m venv .venv
.\.venv\Scripts\Activate.ps1
pip install -r requirements.txt
Copy-Item .env.example .env
uvicorn app.main:app --reload --port 8000
```

## 2) Demarrage frontend

```powershell
cd frontend
npm install
Copy-Item .env.example .env
npm run dev
```

## 3) URLs utiles

- Frontend: http://localhost:5173
- Commandes passees: http://localhost:5173/orders
- API docs: http://localhost:8000/docs
- Health: http://localhost:8000/health

## Variables importantes

Backend `.env`:

- `DATABASE_URL`: SQLite ou PostgreSQL
- `FRONTEND_ORIGIN`: origine autorisee (CORS)
- `API_KEY`: cle API des routes protegees

Frontend `.env`:

- `VITE_API_BASE_URL`: ex `http://localhost:8000/api`
- `VITE_API_KEY`: meme valeur que `API_KEY` backend

## Notes securite

- Validation stricte des payloads avec Pydantic
- SQL via ORM SQLAlchemy (pas de SQL brut)
- CORS restreint
- Cle API pour ecritures (prototype)
- Les montants historiques sont calcules depuis `sale_items.unit_price` / `line_total`, donc un changement de prix produit n'altere pas les anciens tickets

Voir aussi:

- `docs/architecture.md`
- `docs/printer-integration.md`
