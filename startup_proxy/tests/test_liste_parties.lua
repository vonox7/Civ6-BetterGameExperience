-- Test hors jeu de src/liste_parties.lua.
--   lua startup_proxy/tests/test_liste_parties.lua
local function ReadFile(path)
	local f = assert(io.open(path, "rb"));
	local s = f:read("*a");
	f:close();
	return s;
end

local dir = (arg and arg[0] or ""):match("^(.*)[/\\]") or ".";
local SOURCE = ReadFile(dir .. "/../src/liste_parties.lua");

local failures = 0;
local function Expect(name, ok)
	print((ok and "ok      " or "FAIL    ") .. name);
	if not ok then failures = failures + 1; end
end

-- Lua 5.1 (setfenv) comme 5.2 et suivants (environnement passé à load).
local function Charger(src, nom, env)
	if setfenv ~= nil then
		return setfenv(assert(loadstring(src, nom)), env);
	end
	return assert(load(src, nom, "t", env));
end

-- Les fonctions utiles de Lobby.lua, réduites, sans les annotations de type de HavokScript.
-- bUpdate y est une globale jamais remise à faux, comme dans le jeu.
local LOBBY = [[
g_Listings = {};
function IsGameListBatchUpdating() return playByCloud; end
function ClearGameList() g_Listings = {}; g_SelectedServerID = nil; end
function OnGameListUpdated(eAction, idLobby, eLobbyType, eSearchType)
	if(ContextPtr:IsVisible()) then
		if(eSearchType ~= SEARCH) then
			return;
		end
		if (eAction == GAMELISTUPDATE_ADD) then
			local serverTable = Matchmaking.GetGameListEntry(idLobby);
			if (serverTable ~= nil) then
				table.insert(g_Listings, serverTable[1]);
				bUpdate = true;
			end
		else
			if (eAction == GAMELISTUPDATE_REMOVE) then
				for i, v in ipairs(g_Listings) do
					if v == idLobby then table.remove(g_Listings, i); break; end
				end
				bUpdate = true;
			end
		end
		if (not IsGameListBatchUpdating() and bUpdate) then
			SortAndDisplayListings(true);
			if erreurApres then error("erreur après affichage", 0); end
		end
	end
end
function OnGameListComplete()
	if IsGameListBatchUpdating() then SortAndDisplayListings(true); end
end
function UpdateGameList() SortAndDisplayListings(true); end
function SortAndDisplayListings(resetSelection)
	Affichage(#g_Listings, resetSelection);
end
function OnShow() UpdateGameList(); ClearGameList(); end
function OnHide() ClearGameList(); end
Events.MultiplayerGameListUpdated.Add( OnGameListUpdated );
]];

local ADD, REMOVE, SEARCH = 1, 2, 7;

-- preparer(env) : modifie l'environnement entre Lobby.lua et le bloc.
local function NewLobby(preparer)
	local s = { affichages = {}, essais = 0, poses = 0, hidden = false, f = {} };
	local methodes = {
		IsVisible = function() return not s.hidden; end,
		IsHidden = function() return s.hidden; end,
		SetUpdate = function(_, f) s.update = f; s.poses = s.poses + 1; end,
		ClearUpdate = function() s.update = nil; end,
	};
	-- Un userdata, comme dans le jeu, quand la version de Lua permet d'en créer un.
	local ctx = methodes;
	if newproxy ~= nil then
		ctx = newproxy(true);
		getmetatable(ctx).__index = methodes;
	end
	local env = {
		type = type, pcall = pcall, error = error, ipairs = ipairs, table = table,
		GAMELISTUPDATE_ADD = ADD, GAMELISTUPDATE_REMOVE = REMOVE, SEARCH = SEARCH,
		playByCloud = false,
		ContextPtr = ctx,
		Matchmaking = { GetGameListEntry = function(id)
			if id == "erreur" then error("lecture impossible", 0); end
			return { id };
		end },
		Events = { MultiplayerGameListUpdated = {
			Add = function(f) table.insert(s.f, f); end,
			Remove = function(f)
				for i, g in ipairs(s.f) do
					if g == f then table.remove(s.f, i); return; end
				end
			end,
		} },
	};
	env.Affichage = function(nombre, reset)
		s.essais = s.essais + 1;
		if s.casse then error("affichage impossible", 0); end
		table.insert(s.affichages, { nombre = nombre, reset = reset });
	end;
	s.env, s.methodes = env, methodes;
	Charger(LOBBY, "@Lobby.lua", env)();
	if preparer ~= nil then preparer(env, s); end
	s.avant = { trier = env.SortAndDisplayListings, recevoir = env.OnGameListUpdated, inscrite = s.f[1] };
	Charger(SOURCE, "@liste_parties.lua", env)();
	s.Fire = function(action, id, recherche)
		for _, f in ipairs(s.f) do f(action, id, 0, recherche or SEARCH); end
	end;
	s.Lot = function(debut, fin)
		for id = debut, fin do s.Fire(ADD, id); end
	end;
	-- Le moteur n'appelle pas la mise à jour d'un contexte caché ; `force` pour le cas contraire.
	s.Image = function(force)
		if s.update ~= nil and (force or not s.hidden) then return pcall(s.update, 0.016); end
		return true;
	end;
	return s;
end

local s = NewLobby();
Expect("inscription : l'originale est remplacée", #s.f == 1 and s.f[1] ~= s.avant.recevoir and s.f[1] == s.env.OnGameListUpdated);

s.Lot(1, 37);
Expect("37 ajouts : rien d'affiché dans l'image", #s.affichages == 0 and #s.env.g_Listings == 37);
Expect("37 ajouts : une seule demande", s.poses == 1);
s.Image();
Expect("37 ajouts : un affichage, avec les 37", #s.affichages == 1 and s.affichages[1].nombre == 37 and s.affichages[1].reset == true);
s.Image();
Expect("37 ajouts : rien aux images suivantes", #s.affichages == 1 and s.update == nil);
s.Lot(38, 40);
s.Image();
Expect("deux lots sur deux images : deux affichages", #s.affichages == 2 and s.affichages[2].nombre == 40);
s.Fire(REMOVE, 12);
s.Image();
Expect("retrait : un affichage, la partie en moins", #s.affichages == 3 and s.affichages[3].nombre == 39);
s = NewLobby();
s.Fire(ADD, 1, SEARCH + 1);
Expect("autre recherche : arguments transmis, rien en attente", #s.env.g_Listings == 0 and s.update == nil);

-- Appels directs.
s = NewLobby();
s.env.SortAndDisplayListings(false);
Expect("appel direct : tout de suite, argument gardé", #s.affichages == 1 and s.affichages[1].reset == false);
s.Lot(1, 3);
s.env.SortAndDisplayListings(false);
Expect("appel direct pendant l'attente : tout de suite, sélection remise à zéro", #s.affichages == 2 and s.affichages[2].reset == true and s.affichages[2].nombre == 3);
s.Image();
Expect("appel direct pendant l'attente : un seul affichage", #s.affichages == 2 and s.update == nil);
s.env.SortAndDisplayListings(false);
Expect("appel direct ensuite : sélection gardée", s.affichages[3].reset == false);

-- Écran caché avant l'image suivante.
s = NewLobby();
s.Lot(1, 3);
s.hidden = true;
s.env.OnHide();
s.Image(true);
Expect("caché : aucun affichage, attente abandonnée", #s.affichages == 0 and s.update == nil);
s.hidden = false;
s.Image();
Expect("caché puis réaffiché : rien de resté en attente", #s.affichages == 0);
s.Lot(1, 2);
s.hidden = true;
s.env.OnHide();
s.Image();
s.hidden = false;
s.env.OnShow();
Expect("caché sans mise à jour du contexte : OnShow affiche", #s.affichages == 1);
s.Lot(1, 5);
s.Image();
Expect("caché sans mise à jour du contexte : le lot suivant s'affiche", #s.affichages == 2 and s.affichages[2].nombre == 5);

-- PlayByCloud : affiché seulement par OnGameListComplete.
s = NewLobby();
s.env.playByCloud = true;
s.Lot(1, 5);
Expect("PlayByCloud : rien en attente", #s.affichages == 0 and s.poses == 0);
s.env.OnGameListComplete();
Expect("PlayByCloud : affiché à la fin, tout de suite", #s.affichages == 1 and s.affichages[1].nombre == 5);

-- Erreurs.
s = NewLobby();
local ok, err = pcall(s.Fire, ADD, "erreur");
Expect("erreur de l'originale : relancée", not ok and err == "lecture impossible");
s.env.SortAndDisplayListings(true);
Expect("erreur de l'originale : appel direct non retenu", #s.affichages == 1);
s.env.erreurApres = true;
ok, err = pcall(s.Fire, ADD, 1);
s.env.erreurApres = false;
s.Image();
Expect("erreur après la demande : relancée, affichage fait quand même", not ok and err == "erreur après affichage" and #s.affichages == 2);
s = NewLobby();
s.Lot(1, 3);
s.casse = true;
ok, err = s.Image();
Expect("erreur d'affichage : remontée", not ok and err == "affichage impossible" and s.essais == 1);
s.Image();
Expect("erreur d'affichage : pas répétée", s.essais == 1 and s.update == nil);
s.casse = false;
s.Lot(4, 5);
s.Image();
Expect("erreur d'affichage : le lot suivant s'affiche", #s.affichages == 1 and s.affichages[1].nombre == 5);

-- API manquante : rien de modifié.
local function Intact(s)
	return s.env.SortAndDisplayListings == s.avant.trier and s.env.OnGameListUpdated == s.avant.recevoir
		and #s.f == 1 and s.f[1] == s.avant.inscrite and s.poses == 0;
end
local manques = {
	["SortAndDisplayListings"] = function(env) env.SortAndDisplayListings = nil; end,
	["OnGameListUpdated"] = function(env) env.OnGameListUpdated = nil; end,
	["Events"] = function(env) env.Events = nil; end,
	["l'événement"] = function(env) env.Events.MultiplayerGameListUpdated = nil; end,
	["Add"] = function(env) env.Events.MultiplayerGameListUpdated.Add = nil; end,
	["Remove"] = function(env) env.Events.MultiplayerGameListUpdated.Remove = nil; end,
	["ContextPtr"] = function(env) env.ContextPtr = nil; end,
	["SetUpdate"] = function(_, s) s.methodes.SetUpdate = nil; end,
	["ClearUpdate"] = function(_, s) s.methodes.ClearUpdate = nil; end,
	["IsHidden"] = function(_, s) s.methodes.IsHidden = nil; end,
};
for nom, preparer in pairs(manques) do
	Expect("sans " .. nom .. " : rien de modifié", Intact(NewLobby(preparer)));
end
s = NewLobby(function(env)
	local ajouter, premier = env.Events.MultiplayerGameListUpdated.Add, true;
	env.Events.MultiplayerGameListUpdated.Add = function(f)
		if premier then premier = false; error("refusé", 0); end
		ajouter(f);
	end;
end);
Expect("Add en erreur : originale réinscrite, rien de modifié", Intact(s));

-- Le vrai Lobby.lua, s'il est là (pas dans la CI) : les hypothèses du bloc tiennent-elles ?
local JEU = "/steamapps/common/Sid Meier's Civilization VI/";
local LOBBY_LUA = "Base/Assets/UI/FrontEnd/Multiplayer/Lobby.lua";
local MAISON = os.getenv("HOME") or "";
local vrai;
for _, dossier in ipairs({
	MAISON .. "/.local/share/Steam" .. JEU,
	"C:/Program Files (x86)/Steam" .. JEU,
	MAISON .. "/Library/Application Support/Steam" .. JEU .. "Civ6.app/Contents/Assets/",
}) do
	local f = io.open(dossier .. LOBBY_LUA, "rb");
	if f ~= nil then
		vrai = "\n" .. f:read("*a");
		f:close();
		break;
	end
end
if vrai == nil then
	print("saute   Lobby.lua du jeu introuvable : hypothèses non vérifiées");
else
	local function Compte(motif)
		local _, n = vrai:gsub(motif, "");
		return n;
	end
	Expect("jeu : OnGameListUpdated globale, définie une fois", Compte("\nfunction%s+OnGameListUpdated%s*%(") == 1);
	Expect("jeu : SortAndDisplayListings globale, définie une fois", Compte("\nfunction%s+SortAndDisplayListings%s*%(") == 1);
	Expect("jeu : pas de locale du même nom", Compte("local%s+function%s+SortAndDisplayListings") + Compte("local%s+SortAndDisplayListings")
		+ Compte("local%s+function%s+OnGameListUpdated") + Compte("local%s+OnGameListUpdated") == 0);
	Expect("jeu : inscrite par valeur, une fois", Compte("Events%.MultiplayerGameListUpdated%.Add%(%s*OnGameListUpdated%s*%)") == 1);
	Expect("jeu : ni SetUpdate ni ClearUpdate", Compte("SetUpdate") + Compte("ClearUpdate") == 0);
	local corps = vrai:match("\nfunction%s+OnGameListUpdated%s*%(.-\nend") or "";
	Expect("jeu : OnGameListUpdated affiche par la globale, hors lot PlayByCloud",
		corps:find("not IsGameListBatchUpdating()", 1, true) ~= nil and corps:find("SortAndDisplayListings(true)", 1, true) ~= nil);
end

print(failures == 0 and "all passed" or (failures .. " failure(s)"));
os.exit(failures == 0 and 0 or 1);
