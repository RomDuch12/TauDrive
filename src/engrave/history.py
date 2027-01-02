"""Annuler et refaire / Undo and redo.

Sur un poste d'atelier, un `Ctrl+Z` manquant se paie en plaques : on
rattrape une fausse manœuvre en refaisant le dessin, ou pire, on ne la
rattrape pas et elle part à la gravure.

L'historique retient des **instantanés du document entier**, sous la même
forme que l'enregistrement. C'est plus simple qu'un journal d'opérations
inverses, et surtout plus sûr : rien ne peut se désynchroniser entre ce
qui a été fait et ce qui est censé le défaire. Un document de gravure pèse
quelques kilo-octets — le coût est sans commune mesure avec le risque. Un
DXF d'atelier peut compter des centaines de milliers de points : les
états en partagent les couples, immuables, au lieu de les recopier —
voir `serialize.shape_to_dict`.

Les instantanés sont **regroupés dans le temps** : un déplacement à la
souris produit des dizaines de modifications, qui doivent se défaire d'un
seul coup et non pixel par pixel.
"""
from __future__ import annotations

from . import serialize
from .model import Document, Path
from .toolpath import keep_path_token, path_token

#: Nombre d'états conservés. Au-delà, les plus anciens sont oubliés.
DEPTH = 60


class _Etat(dict):
    """Un instantané, et le numéro de cache de chacun de ses tracés.

    Les formes rendues par *Annuler* sont des objets neufs : sans leur
    numéro, hachures et zones de remplissage se recalculaient toutes, et
    un Ctrl+Z sur un dessin séparé prenait deux à quatre secondes.
    """
    jetons: dict


class History:
    """Pile d'instantanés d'un document, avec un curseur."""

    def __init__(self, document: Document) -> None:
        self._states: list[dict] = [self._snap(document)]
        self._index = 0
        self._quitte = -1              # l'état d'où vient le dernier pas

    @staticmethod
    def _snap(document: Document) -> dict:
        etat = _Etat(serialize.document_to_dict(document))
        etat.jetons = {s.id: path_token(s) for s in document.shapes
                       if isinstance(s, Path)}
        return etat

    # -- enregistrement ----------------------------------------------------

    def record(self, document: Document) -> bool:
        """Retient l'état courant s'il diffère du dernier. Vrai s'il a servi.

        Tout ce qui suit le curseur est abandonné : refaire n'a plus de
        sens dès qu'on repart dans une autre direction.
        """
        state = self._snap(document)
        garde = self._states[self._index]
        # Le nom du travail ne s'annule pas — voir `_apply_history`. Compté
        # comme un coup, il donnait un « Annulé » sans effet ; et une fois
        # remonté avant lui, le moindre rafraîchissement croyait à une
        # modification et vidait « Refaire ».
        if {**state, 'name': ''} == {**garde, 'name': ''}:
            garde['name'] = state.get('name')
            return False
        del self._states[self._index + 1:]
        self._states.append(state)
        if len(self._states) > DEPTH:
            self._states.pop(0)
        self._index = len(self._states) - 1
        return True

    # -- parcours ----------------------------------------------------------

    def can_undo(self) -> bool:
        return self._index > 0

    def can_redo(self) -> bool:
        return self._index < len(self._states) - 1

    def undo(self) -> Document | None:
        if not self.can_undo():
            return None
        self._index -= 1
        self._quitte = self._index + 1
        return self._document()

    def redo(self) -> Document | None:
        if not self.can_redo():
            return None
        self._index += 1
        self._quitte = self._index - 1
        return self._document()

    def touched(self) -> list[str]:
        """Les formes que le dernier pas vient de rendre ou de changer.

        Celles qu'il a retirées n'y sont pas : il n'en reste rien à
        montrer.
        """
        if not 0 <= self._quitte < len(self._states):
            return []
        avant = {s.get('id'): s
                 for s in self._states[self._quitte].get('shapes', ())}
        return [s['id'] for s in self._states[self._index].get('shapes', ())
                if s.get('id') and avant.get(s['id']) != s]

    def _document(self) -> Document | None:
        try:
            etat = self._states[self._index]
            document = serialize.document_from_dict(etat)
            for brut, s in zip(etat['shapes'], document.shapes):
                # aux mêmes points seulement : la relecture en écarte
                # parfois d'illisibles
                if (isinstance(s, Path) and s.id in etat.jetons
                        and s.id == brut.get('id')
                        and s.polylines == brut.get('polylines')):
                    keep_path_token(s, etat.jetons[s.id])
            return document
        except Exception:
            # un état illisible ne doit pas emporter l'application : on le
            # retire et on s'en tient là
            del self._states[self._index]
            self._index = max(0, self._index - 1)
            return None

    def depth(self) -> tuple[int, int]:
        """(coups annulables, coups refaisables) — pour les libellés."""
        return self._index, len(self._states) - 1 - self._index
