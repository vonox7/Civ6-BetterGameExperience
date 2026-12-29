-- ===========================================================================
-- Civ6RolloverProxy (src/ui_diag_priorites.lua) : builds de diagnostic seulement. Annonce dans le chat
-- de ce joueur chaque départage de `priorites` (merveille au plus gros excédent, personnage illustre au
-- plus de points, victoire culturelle à la plus grande marge), avec les valeurs comparées et ce qu'aurait
-- donné l'ordre du salon. Rien n'est envoyé : chaque machine calcule la même chose. Ajouté à la fin d'InGame.lua.
--   Civ6RolloverProxy_DiagPriorites() -> prochaine ligne de la file (src/priorites_diag.rs, qui en
--                                        décrit le format), ou rien
-- La file reste dans le proxy jusqu'à sa lecture : une ligne arrivée pendant que « No First/Last moves »
-- retient le début du tour attend le prochain événement. LuaEvents.BGD_DepartTexte
-- (ui_depart_chat.lua) ajoute la ligne au chat.
-- ===========================================================================
do
local BGD_DiagPrioritesOk, BGD_DiagPrioritesErr = pcall(function()
	if BGD_DiagPriorites ~= nil or Civ6RolloverProxy_DiagPriorites == nil then
		return;
	end
	BGD_DiagPriorites = true;
	local MAX_PAR_LECTURE = 40;   -- la file du proxy en garde 32

	local function Nom(j)
		local ok, nom = pcall(function() return Locale.Lookup(PlayerConfigurations[j]:GetPlayerName()); end);
		if ok and nom ~= nil and nom ~= "" then return nom; end
		return "joueur " .. tostring(j);
	end

	local function NomDe(tableau, index, defaut)
		local ok, nom = pcall(function() return Locale.Lookup(GameInfo[tableau][index].Name); end);
		if ok and nom ~= nil and nom ~= "" then return nom; end
		return defaut .. " n° " .. tostring(index);
	end

	-- 24.8 du jeu en texte ; l'excédent porte toujours son signe.
	local function Valeur(v, signe, decimales)
		local s = string.format("%." .. decimales .. "f", math.abs(v) / 256);
		s = string.gsub(s, "%.", ",");
		if v < 0 then return "−" .. s; end
		return (signe and "+" or "") .. s;
	end

	local function Liste(valeurs, signe)
		local decimales = 1;
		-- Deux premiers différents mais affichés pareils : le chiffre qui les départage.
		if #valeurs > 1 and valeurs[1].v ~= valeurs[2].v
			and Valeur(valeurs[1].v, signe, 1) == Valeur(valeurs[2].v, signe, 1) then
			decimales = 3;
		end
		local t = {};
		for _, x in ipairs(valeurs) do
			table.insert(t, Nom(x.j) .. " " .. Valeur(x.v, signe, decimales));
		end
		return table.concat(t, " ; ");
	end

	-- Victoire culturelle. Marge : visiteurs moins touristes domestiques de l'adversaire le plus difficile.
	local function TexteCulture(ligne)
		local pris, gagnant, salon, egalite, liste = string.match(ligne, "^C;0;([01]);(%-?%d+);([^;]+);([01]);(.+)$");
		if pris == nil then return nil; end
		gagnant = tonumber(gagnant);
		local t = {};
		for j, v in string.gmatch(liste, "(%d+):(%-?%d+)") do
			v = tonumber(v);
			table.insert(t, Nom(tonumber(j)) .. " " .. (v < 0 and "−" or "+") .. tostring(math.abs(v)));
		end
		local texte = "BGE diag : victoire culturelle. Marge en touristes : " .. table.concat(t, " ; ") .. ". ";
		if gagnant < 0 then
			return texte .. "Personne ne gagne (l'ordre du salon aurait fait gagner " .. Nom(tonumber(salon)) .. ").";
		end
		if pris ~= "1" then
			return texte .. Nom(gagnant) .. " remplit la condition, mais le jeu n'a pas donné la victoire.";
		end
		local notes = {};
		if egalite == "1" then table.insert(notes, "égalité, ordre du salon"); end
		if salon == "-" then
			table.insert(notes, "le jeu d'origine ne l'aurait constatée qu'au tour suivant");
		elseif tonumber(salon) ~= gagnant then
			table.insert(notes, "l'ordre du salon aurait fait gagner " .. Nom(tonumber(salon)));
		elseif egalite ~= "1" then
			table.insert(notes, "même résultat que l'ordre du salon");
		end
		return texte .. "Va à " .. Nom(gagnant) .. " (" .. table.concat(notes, " ; ") .. ").";
	end

	local function Texte(ligne)
		if string.sub(ligne, 1, 2) == "C;" then return TexteCulture(ligne); end
		local genre, index, pris, gagnant, salon, egalite, liste =
			string.match(ligne, "^([MP]);(%-?%d+);([01]);(%d+);([^;]+);([01]);(.+)$");
		if genre == nil then return nil; end
		local merveille = genre == "M";
		gagnant = tonumber(gagnant);
		local valeurs = {};
		for j, v in string.gmatch(liste, "(%d+):(%-?%d+)") do
			table.insert(valeurs, { j = tonumber(j), v = tonumber(v) });
		end
		local texte = "BGE diag : ";
		if merveille then
			texte = texte .. "merveille disputée (" .. NomDe("Buildings", tonumber(index), "bâtiment") .. "). Production en excédent : ";
		else
			texte = texte .. "personnage illustre disputé (" .. NomDe("GreatPersonIndividuals", tonumber(index), "personnage") .. "). Points : ";
		end
		texte = texte .. Liste(valeurs, merveille) .. ". ";
		if pris ~= "1" then
			if merveille then
				return texte .. Nom(gagnant) .. " avait la priorité, mais le jeu ne la lui a pas donnée.";
			end
			return texte .. Nom(gagnant) .. " avait la priorité, mais le jeu a refusé.";
		end
		local notes = {};
		if egalite == "1" then
			table.insert(notes, tonumber(salon) == gagnant and "égalité, ordre du salon" or "égalité en tête");
		end
		if salon == "v" then
			table.insert(notes, "l'ordre du salon aurait donné une autre de ses villes");
		elseif salon == "-" then
			table.insert(notes, "le jeu d'origine ne l'aurait proposé à personne ce tour-ci");
		elseif salon == "?" then
			table.insert(notes, "résultat de l'ordre du salon incertain");
		elseif tonumber(salon) ~= gagnant then
			table.insert(notes, "l'ordre du salon aurait donné " .. Nom(tonumber(salon)));
		elseif egalite ~= "1" then
			table.insert(notes, "même résultat que l'ordre du salon");
		end
		return texte .. (merveille and "Va à " or "Proposé à ") .. Nom(gagnant) .. " (" .. table.concat(notes, " ; ") .. ").";
	end

	local function Vider()
		for _ = 1, MAX_PAR_LECTURE do
			local ligne = Civ6RolloverProxy_DiagPriorites();
			if ligne == nil then return; end
			-- Une ligne en échec ne retient pas les suivantes.
			local ok, texte = pcall(Texte, ligne);
			if not ok or texte == nil then texte = "BGE diag : " .. tostring(ligne); end
			print(texte);
			local dit, err = pcall(function() LuaEvents.BGD_DepartTexte("[COLOR_Civ6Yellow]" .. texte .. "[ENDCOLOR]"); end);
			if not dit then print("BGD diag priorites echec " .. tostring(err)); end
		end
	end

	local function Protege()
		local ok, err = pcall(Vider);
		if not ok then print("BGD diag priorites echec " .. tostring(err)); end
	end

	-- Le second passe aussi chez un observateur, et quand le début du tour est retenu.
	Events.LocalPlayerTurnBegin.Add(Protege);
	Events.GameCoreEventPublishComplete.Add(Protege);
end);
if not BGD_DiagPrioritesOk then
	print("BGD diag priorites echec " .. tostring(BGD_DiagPrioritesErr));
end
end
