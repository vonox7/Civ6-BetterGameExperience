-- Test hors jeu du débit des annonces de src/salon.lua :
--   lua startup_proxy/tests/test_salon_conflit.lua [autre salon.lua]
-- Salon asynchrone : BroadcastPlayerInfo met un message en file pour chaque machine, et chaque
-- machine a sa propre idée de son emplacement et de celui de l'hôte. Un joueur qui a manqué le swap
-- de l'hôte se croit à sa place (analyses/lobby/README.md) : sans limite, les deux machines se
-- réécrivent sans fin. Les tics du minuteur alternent avec les livraisons.

local dir = arg[0]:match("^(.*)[/\\]") or ".";
local function ReadFile(path)
	local f = assert(io.open(path, "rb"));
	local s = f:read("a");
	f:close();
	return s;
end
local BLOCK = ReadFile(dir .. "/../../textes/bgd_textes.lua") .. ReadFile(dir .. "/../../textes/bgd_texte.lua")
	.. ReadFile(arg[1] or (dir .. "/../src/salon.lua"));

local LIVRAISONS = 400;  -- par tic au plus : une boucle sans fin se voit, sans bloquer le test

local failures = 0;
local function check(cond, what)
	if not cond then
		failures = failures + 1;
		print("ÉCHEC : " .. what);
	end
end

local function NewEvents()
	return setmetatable({}, { __index = function(t, k)
		local e = { handlers = {} };
		e.Add = function(h) table.insert(e.handlers, h); end
		e.Fire = function(...) for _, h in ipairs(e.handlers) do h(...); end end
		rawset(t, k, e);
		return e;
	end });
end

local function Copie(t)
	local c = {};
	for k, v in pairs(t) do c[k] = v; end
	return c;
end

-- `joueurs` : { nom, place = emplacement réel, croit = le sien d'après lui, hote = celui de l'hôte
-- d'après lui } ; le premier est l'hôte.
local function NewLobby(joueurs)
	local l = { machines = {}, file = {}, debut = 1 };
	local jetons, vraiHote = 0, joueurs[1].place;
	local configs = {};
	for s = 0, 11 do configs[s] = {}; end
	for i, j in ipairs(joueurs) do
		local place, hote = j.croit or j.place, j.hote or vraiHote;
		local m = { nom = j.nom, place = place, reelle = j.place, envois = 0, medias = 1, log = "", values = {} };
		l.machines[i] = m;
		for s = 0, 11 do m.values[s] = {}; end
		m.events, m.luaEvents = NewEvents(), NewEvents();
		local env = setmetatable({}, { __index = _G });
		m.env = env;
		env.Events, env.LuaEvents = m.events, m.luaEvents;
		env.ContextPtr = {
			IsHidden = function() return m.cache == true; end,
			SetHideHandler = function(_, f) m.surCache = f; end,
		};
		env.Locale = { GetCurrentLanguage = function() return { Type = "en_US" }; end, Lookup = function(s) return s; end };
		env.SlotStatus = { SS_TAKEN = 1, SS_OPEN = 2, SS_OBSERVER = 3 };
		env.ChatTargetTypes = { CHATTARGET_ALL = -1, CHATTARGET_PLAYER = -3 };
		local minuteur = {};
		function minuteur:RegisterEndCallback(f) self.fin = f; end
		function minuteur:SetToBeginning() end
		function minuteur:Play() self.joue = true; end
		env.Controls = { BGD_SalonMinuteur = minuteur };
		env.GameConfiguration = {
			GetValue = function() end,
			IsNetworkMultiplayer = function() return true; end,
			IsHotseat = function() return false; end,
			IsPlayByCloud = function() return false; end,
			GetMultiplayerPlayerIDs = function()
				local ids = {};
				for s = 0, 11 do ids[#ids + 1] = s; end
				return ids;
			end,
		};
		env.PlayerConfigurations = setmetatable({}, { __index = function(_, pid)
			if m.values[pid] == nil then return nil; end
			return {
				GetValue = function(_, k)
					local v = m.values[pid][k];
					if v == "" then return nil; end
					return v;
				end,
				SetValue = function(_, k, v) m.values[pid][k] = v; end,
				IsHuman = function() return m.values[pid].NETWORK_NAME ~= nil; end,
				GetSlotStatus = function() return m.values[pid].NETWORK_NAME ~= nil and 1 or 2; end,
				GetPlayerName = function() return m.values[pid].NETWORK_NAME or "?"; end,
				GetReady = function() return false; end,
			};
		end });
		env.Network = {
			IsGameHost = function() return place == hote; end,
			GetGameHostPlayerID = function() return hote; end,
			GetLocalPlayerID = function() return place; end,
			IsPlayerConnected = function(pid) return m.values[pid] ~= nil and m.values[pid].NETWORK_NAME ~= nil; end,
			SendChat = function() end,
			BroadcastPlayerInfo = function()
				m.envois = m.envois + 1;
				for _, d in ipairs(l.machines) do
					if d.ouvert then
						l.file[#l.file + 1] = { vers = d, de = m, place = place, valeurs = Copie(m.values[place]) };
					end
				end
			end,
		};
		env.StartLaunchCountdown = function() end;
		env.Civ6Proxy_Version = function() return "0.1.0"; end;
		env.Civ6Proxy_Jeton = function() jetons = jetons + 1; return "j" .. jetons; end;
		env.Civ6Proxy_FixerPol = function(actif) m.pol = actif == 1; end;
		env.Civ6Proxy_Journal = function(t) m.log = m.log .. t .. "\n"; end;
		env.Civ6Proxy_NiveauDeparts = function() return 1; end;
		env.Civ6Proxy_NiveauSynchro = function() return 1; end;
		env.Civ6Proxy_SynchroCompacteProtocole = function() return 1; end;
		env.Civ6Proxy_PolBits = function() return 31; end;
		env.Civ6Proxy_MediasPings = function() return m.medias; end;
		assert(load(BLOCK, "=salon.lua", "t", env))();
	end

	-- Le joueur `i` arrive : la config de l'hôte, puis l'ouverture de son salon.
	function l.entrer(i)
		local m = l.machines[i];
		local nom = m.nom .. "@" .. (1000 + i);
		for _, d in ipairs(l.machines) do
			if d.ouvert or d == m then
				if d == m and i > 1 then
					for s = 0, 11 do m.values[s] = Copie(l.machines[1].values[s]); end
				end
				d.values[m.reelle].NETWORK_NAME = nom;
				if d ~= m then d.events.MultiplayerPlayerConnected.Fire(m.reelle); end
			end
		end
		m.ouvert = true;
		(i == 1 and m.luaEvents.HostGame_ShowStagingRoom or m.luaEvents.JoiningRoom_ShowStagingRoom).Fire();
	end
	function l.livrer(max)
		for _ = 1, max or LIVRAISONS do
			local x = l.file[l.debut];
			if x == nil then return; end
			l.file[l.debut] = false;
			l.debut = l.debut + 1;
			if x.vers ~= x.de then x.vers.values[x.place] = Copie(x.valeurs); end
			x.vers.events.PlayerInfoChanged.Fire(x.place);
		end
	end
	function l.tic(n)
		for _ = 1, n do
			l.livrer();
			for _, m in ipairs(l.machines) do
				local t = m.env.Controls.BGD_SalonMinuteur;
				if t.joue and not m.cache then t.joue = false; t.fin(); end
			end
		end
		l.livrer();
	end
	function l.vide() return l.file[l.debut] == nil; end
	-- La copie de chaque machine est celle du propriétaire de l'emplacement : pour les `n` premiers
	-- joueurs, tous par défaut.
	function l.accord(n)
		for i = 1, n or #l.machines do
			local a = l.machines[i];
			for _, b in ipairs(l.machines) do
				for _, k in ipairs({ "BGD_VERSION", "BGD_VERDICT", "BGD_MEDIAS", "BGD_POL_BITS" }) do
					if (a.values[a.place][k] or "") ~= (b.values[a.place][k] or "") then return false; end
				end
			end
		end
		return true;
	end
	function l.etat()
		local t = {};
		for _, m in ipairs(l.machines) do
			check(not m.log:find("erreur", 1, true), m.nom .. " : " .. tostring(m.log:match("[^\n]*erreur[^\n]*")));
			t[#t + 1] = m.nom .. "=" .. m.envois;
		end
		return table.concat(t, " ");
	end
	return l;
end

-- Diffusions au plus par machine en `tics` tics : les 10 crédits dépensés tout de suite, puis un
-- crédit par intervalle, qui double chaque fois qu'il est dépensé (8, 16, 32, 32...). Un de plus :
-- une machine qui ne vide pas son seau au premier tour regagne un crédit, à 4 tics, avant le zéro.
local function Borne(tics)
	local n, intervalle, t = 10 + 1, 8, 8;
	while t <= tics do
		n = n + 1;
		intervalle = math.min(intervalle * 2, 32);
		t = t + intervalle;
	end
	return n;
end
assert(Borne(120) == 16);

-- 1. Tout le monde est d'accord : tout part tout de suite, sans limite atteinte.
do
	local l = NewLobby({ { nom = "Hôte", place = 1 }, { nom = "Bob", place = 2 }, { nom = "Zoé", place = 3 } });
	for i = 1, 3 do
		l.entrer(i);
		l.livrer();
	end
	check(l.vide() and l.accord(), "d'accord : stable, chacun a les annonces de tous, sans attendre un tic");
	for _, m in ipairs(l.machines) do
		check(m.pol == true, "d'accord : POL actifs chez " .. m.nom);
	end
	local avant = l.etat();
	l.tic(60);
	check(l.etat() == avant, "d'accord : plus rien ensuite (" .. avant .. " puis " .. l.etat() .. ")");
	for _, m in ipairs(l.machines) do
		check(not m.log:find("throttled", 1, true), "d'accord : débit jamais limité chez " .. m.nom);
	end
	print("d'accord : " .. avant);
end

-- 2. Le nouveau venu se croit à l'emplacement 1, celui de l'hôte ; il voit l'hôte au 0 (swap manqué)
-- ou à sa propre place.
for _, cas in ipairs({ { "hôte vu au 0", 0 }, { "se croit l'hôte", 1 } }) do
	local l = NewLobby({ { nom = "Hôte", place = 1 }, { nom = "Bob", place = 2 }, { nom = "Zoé", place = 3 },
		{ nom = "Léo", place = 0, croit = 1, hote = cas[2] } });
	for i = 1, 4 do l.entrer(i); end
	l.tic(120);
	print("conflit, " .. cas[1] .. ", 120 tics : " .. l.etat());
	check(l.vide(), "conflit, " .. cas[1] .. " : plus de message en attente entre deux tics");
	for _, m in ipairs(l.machines) do
		check(m.envois <= Borne(120), "conflit, " .. cas[1] .. " : " .. m.nom .. " diffuse " .. m.envois .. " fois, au plus "
			.. Borne(120));
	end
	check(l.machines[1].log:find("throttled", 1, true) ~= nil, "conflit, " .. cas[1] .. " : limite au journal de l'hôte");
end

-- 3. Une publication retenue part quand un crédit revient ; celle du lancement part sans crédit.
do
	local l = NewLobby({ { nom = "Hôte", place = 0 }, { nom = "Bob", place = 1 } });
	l.entrer(1);
	l.entrer(2);
	l.livrer();
	local hote, bob = l.machines[1], l.machines[2];
	local function Changer(n)
		for _ = 1, n do
			bob.medias = 1 - bob.medias;
			bob.events.PlayerInfoChanged.Fire(1);
		end
		l.livrer();
	end
	Changer(20);
	check(bob.envois == 10, "retenue : 10 diffusions sans tic (" .. bob.envois .. ")");
	local _, lignes = bob.log:gsub("throttled", "");
	check(lignes == 1, "retenue : une ligne au journal (" .. lignes .. ")");
	check(not l.accord(), "retenue : l'hôte n'a pas encore la dernière valeur");
	l.tic(7);
	check(bob.envois == 10, "retenue : rien avant le retour d'un crédit");
	l.tic(1);
	check(bob.envois == 11 and l.accord(), "retenue : une seule diffusion, l'hôte a la dernière valeur");
	l.tic(30);
	check(bob.envois == 11, "retenue : plus rien ensuite (" .. bob.envois .. ")");

	Changer(4);
	check(not l.accord(), "lancement : une valeur est retenue");
	local avant = bob.envois;
	bob.env.StartLaunchCountdown();
	l.livrer();
	check(bob.envois == avant + 1 and l.accord(), "lancement : diffusée sans crédit");
	bob.env.StartLaunchCountdown();
	l.tic(40);
	check(bob.envois == avant + 1, "lancement : rien de plus à diffuser");
	l.etat();

	-- Seau plein : l'intervalle revient à 4 tics, et chaque crédit revenu sert.
	l.tic(400);
	avant = bob.envois;
	Changer(15);
	check(bob.envois == avant + 10, "seau plein : de nouveau 10 diffusions");
	l.tic(8);
	check(bob.envois == avant + 11, "seau plein : premier crédit 8 tics après, pas 32");

	-- L'événement de connexion passe l'identifiant du joueur : ce n'est pas `force`.
	avant = bob.envois;
	bob.medias = 1 - bob.medias;
	bob.events.MultiplayerPlayerConnected.Fire(1);
	check(bob.envois == avant, "connexion d'un joueur : soumise au débit");

	-- Le salon se cache (lancement) avec une valeur retenue : elle part aussitôt, une fois, sans
	-- compter sur le minuteur, arrêté ici tant que le salon est caché.
	check(not l.accord(), "salon caché : une valeur est retenue");
	bob.cache = true;
	bob.surCache();
	l.livrer();
	check(bob.envois == avant + 1 and l.accord(), "salon caché : diffusée sans crédit ni tic");
	l.tic(40);
	check(bob.envois == avant + 1, "salon caché : une seule fois");

	-- Sans l'appel au moment où il se cache : au PlayerInfoChanged suivant.
	bob.cache = false;
	avant = bob.envois;
	Changer(1);
	check(bob.envois == avant and not l.accord(), "salon caché, secours : une valeur est retenue");
	bob.cache = true;
	bob.events.PlayerInfoChanged.Fire(0);
	l.livrer();
	check(bob.envois == avant + 1 and l.accord(), "salon caché, secours : diffusée à l'événement suivant");
end

-- 4. Onze arrivées d'un coup : chaque client finit avec le bon verdict de l'hôte.
do
	local joueurs = {};
	for s = 0, 11 do joueurs[#joueurs + 1] = { nom = "J" .. s, place = s }; end
	local l = NewLobby(joueurs);
	l.entrer(1);
	l.livrer();
	for i = 2, 12 do
		l.entrer(i);
		l.livrer(7);
	end
	l.tic(120);
	print("onze arrivées : " .. l.etat());
	check(l.machines[1].log:find("throttled", 1, true) ~= nil, "onze arrivées : l'hôte a atteint la limite");
	check(l.vide() and l.accord(1), "onze arrivées : stable, chacun a les valeurs de l'hôte");
	for _, m in ipairs(l.machines) do
		local actif, jetons = tostring(m.values[0].BGD_VERDICT):match(":([01]):(.*)$");
		local _, n = tostring(jetons):gsub("[^,]+", "");
		check(actif == "1" and n == 11 and m.pol == true, "onze arrivées : verdict 1 et 11 jetons chez " .. m.nom
			.. " (" .. tostring(m.values[0].BGD_VERDICT) .. ")");
	end
end

if failures > 0 then
	print(failures .. " échec(s)");
	os.exit(1);
end
print("salon.lua, débit des annonces : tous les tests passent");
