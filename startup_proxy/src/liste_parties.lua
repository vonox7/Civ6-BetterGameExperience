-- Liste des parties en ligne : un seul affichage par image, au lieu d'un par partie reçue.
(function()
	-- OnGameListUpdated (Lobby.lua) trie et reconstruit toute la liste à chaque partie reçue, et Steam
	-- les livre en rafale dans une même image : 37 appels, 3,7 s de gel mesurées. Chaque partie reste
	-- ajoutée ou retirée tout de suite ; seul l'affichage attend l'image suivante, une fois pour tout
	-- le lot. PlayByCloud n'affiche pas dans OnGameListUpdated : rien n'y est retenu.
	local evenement = Events ~= nil and Events.MultiplayerGameListUpdated or nil;
	-- ContextPtr est un userdata dans le jeu : seules ses méthodes sont vérifiées.
	if type(SortAndDisplayListings) ~= "function" or type(OnGameListUpdated) ~= "function"
		or evenement == nil or type(evenement.Add) ~= "function" or type(evenement.Remove) ~= "function"
		or ContextPtr == nil or type(ContextPtr.SetUpdate) ~= "function"
		or type(ContextPtr.ClearUpdate) ~= "function" or type(ContextPtr.IsHidden) ~= "function" then
		return;
	end

	local afficher = SortAndDisplayListings;
	local recevoir = OnGameListUpdated;
	local retenir = false;
	local enAttente = false;
	local resetEnAttente = false;  -- resetSelection de l'affichage en attente

	local function Afficher(resetSelection)
		if retenir then
			enAttente = true;
			resetEnAttente = resetEnAttente or resetSelection;
			return;
		end
		-- L'affichage en attente est couvert par celui-ci, qui remet la sélection à zéro à sa place.
		-- Attente effacée avant d'afficher : une erreur ne doit pas la laisser derrière elle.
		local reset = resetEnAttente or resetSelection;
		enAttente = false;
		resetEnAttente = false;
		return afficher(reset);
	end

	local function ImageSuivante()
		-- Avant d'afficher : une erreur d'affichage ne doit pas se répéter à chaque image.
		ContextPtr:ClearUpdate();
		if not enAttente then
			return;
		end
		if ContextPtr:IsHidden() then
			-- OnHide a vidé la liste ; OnShow la redemandera.
			enAttente = false;
			resetEnAttente = false;
			return;
		end
		Afficher(resetEnAttente);
	end

	local function Recevoir(...)
		local dejaEnAttente = enAttente;
		retenir = true;
		local ok, err = pcall(recevoir, ...);
		retenir = false;
		-- Posé au passage en attente, sans drapeau à part : si l'écran est caché avant l'image
		-- suivante, l'affichage direct d'OnShow efface l'attente et le lot suivant repose l'appel.
		if enAttente and not dejaEnAttente then
			ContextPtr:SetUpdate(ImageSuivante);
		end
		if not ok then
			error(err, 0);
		end
	end

	-- Initialize() a inscrit OnGameListUpdated par valeur : redéfinir la globale ne suffit pas.
	local retiree = false;
	local pose = pcall(function()
		evenement.Remove(recevoir);
		retiree = true;
		evenement.Add(Recevoir);
	end);
	if not pose then
		if retiree then
			evenement.Add(recevoir);
		end
		return;
	end
	SortAndDisplayListings = Afficher;
	OnGameListUpdated = Recevoir;
end)();
