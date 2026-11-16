# 🚀 Guide de lancement — Caisse Twirling Club Belfortain

Ce guide explique **comment démarrer l'application** et ce qu'il se passe, en mots simples.

---

## C'est quoi cette application ?

Une **caisse enregistreuse** qui tourne sur votre PC. Elle sert à :
- vendre des produits (crêpes, café…),
- imprimer un ticket sur l'imprimante,
- suivre les ventes et les statistiques.

Elle fonctionne **en local** (sur votre PC), sans internet. On peut aussi l'utiliser **depuis un téléphone** connecté au même Wi-Fi.

L'application est composée de **2 parties** qui doivent tourner en même temps :
1. **Le serveur** (le « cerveau ») : gère les données et **envoie les tickets à l'imprimante**.
2. **L'interface** (les « écrans ») : ce que vous voyez et cliquez dans le navigateur.

---

## ✅ Méthode simple : le lanceur (recommandé)

1. Double-cliquez sur **`Lancer-POS.bat`** (dans le dossier `pos-app`).
2. La **première fois**, Windows demande une autorisation (pare-feu) → cliquez **Oui**.
3. Une fenêtre noire **« POS Serveur »** s'ouvre. **Ne la fermez pas.**
4. Le navigateur s'ouvre tout seul sur la caisse (adresse **http://localhost:8000**).
5. **Première fois** : cliquez **« Créer un compte admin »**, choisissez votre pseudo + mot de passe.
   Vous obtenez votre **boutique** (événements, produits, caissiers). Ensuite, connectez-vous normalement.

Tout passe par **un seul serveur, un seul port (8000)** : l'interface ET l'impression.

Pour **fermer** l'application : fermez la fenêtre noire « POS Serveur ».

> 💡 Si rien ne s'imprime, vérifiez que l'imprimante est allumée et bien choisie dans
> **Paramètres → Configuration → Imprimante** (le réglage est mémorisé par compte).

---

## 📱 Utiliser depuis un téléphone (même Wi-Fi)

Le pare-feu est déjà ouvert par le lanceur (étape 2 ci-dessus). Ensuite :

**Le plus simple : le QR code.**
1. Sur le PC, ouvrez l'app et allez dans **Paramètres → Configuration**.
2. Section **« Ouvrir sur téléphone (QR code) »** : scannez le QR code avec l'appareil
   photo du téléphone (connecté au **même Wi-Fi**). L'app s'ouvre toute seule.
3. Connectez-vous (mêmes identifiants que sur le PC).

**À la main (si besoin) :**
1. Sur le PC, tapez `ipconfig`, notez **« Adresse IPv4 »** (ex. `192.168.1.12`).
2. Sur le téléphone, allez sur **`http://192.168.1.12:8000`**.

> L'impression se fait toujours par le PC (c'est lui qui a l'imprimante).

---

## 🛠️ Méthode manuelle (si le `.bat` ne marche pas)

Une seule fenêtre de commande suffit :

```
:: 1) Construire l'interface (à refaire seulement si le code change)
cd pos-app\frontend
npm run build

:: 2) Démarrer le serveur (interface + API + impression)
cd ..\backend
.venv\Scripts\python.exe -m uvicorn app.main:app --host 0.0.0.0 --port 8000
```

Puis ouvrez le navigateur sur **http://localhost:8000**.

> La première fois seulement, installez les dépendances :
> - serveur : `cd pos-app\backend` puis `.venv\Scripts\python.exe -m pip install -r requirements.txt`
> - interface : `cd pos-app\frontend` puis `npm install`

---

## Avec quelles technologies, et pourquoi ?

| Partie | Technologie | Pourquoi |
|--------|-------------|----------|
| Serveur | **Python + FastAPI** | Simple, rapide, parfait pour créer une « API » (le cerveau). |
| Base de données | **SQLite** | Un seul fichier (`pos.db`), aucune installation, idéal en local. |
| Interface | **Vue.js + Vuetify** | Pour des écrans modernes et qui s'adaptent au téléphone. |
| Impression | **PowerShell + ESC/POS** | Envoie le ticket **directement** à l'imprimante, sans fenêtre « Imprimer ». |

---

## Comptes et sécurité

- Les comptes se créent **dans l'application** (page « Créer un compte admin »), plus aucun mot de passe écrit dans un fichier.
- Chaque **admin** gère sa propre boutique et ses **caissiers** (Paramètres → Caissiers).
- Chacun change son mot de passe dans **Paramètres → Mon compte**.
- Les mots de passe ne sont jamais stockés en clair (ils sont « hachés »).
