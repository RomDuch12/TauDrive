"""Recommandations de paramètres, et leur audit / Parameter advice.

Des jeux de paramètres circulent : forums, notices de constructeurs,
assistants conversationnels. Ils sont souvent **justes en physique et faux
sur la machine** — parce qu'ils viennent d'une source différente, d'une
lentille différente, ou d'aucune machine en particulier.

Ce module fait deux choses.

1. Il porte une **table de recommandations** par matière et par rendu.
2. Il les **audite** contre ce que la machine sait réellement faire :
   les formes d'onde de sa source, sa vitesse maximale, son diamètre de
   spot. Chaque recommandation sort avec un verdict, et
   celles qui ne passent pas sont **montrées barrées, pas cachées** —
   savoir qu'un réglage est hors d'atteinte vaut mieux que de le
   chercher.

Rien ici n'est appliqué automatiquement. Une recommandation est un point
de départ à valider sur chute, jamais un réglage de production : c'est le
rôle du coupon d'essai.
"""
from __future__ import annotations

from dataclasses import dataclass, field

from . import couples

#: Verdicts d'audit, du plus grave au plus anodin.
REFUSE, RESERVE, TENU = 'refusé', 'réserve', 'tenu'

#: Diamètre de spot de la majorité des outils du magasin, en mm.
#: Cf. `reference/magasin-outils.md` §3.
SPOT_MM = 0.03

#: Vitesse maximale des axes optiques, en mm/min.
#: Cf. `reference/limites-machine.md` §1 — trois sources concordantes.
V_MAX_MM_MIN = 200_000.0

#: Recouvrement minimal voulu entre deux impulsions.
#:
#: Le faisceau avance de v/f entre deux tirs. Si ce pas dépasse le
#: diamètre de spot, la gravure devient pointillée. Deux fois le
#: recouvrement est la règle d'un marquage propre.
OVERLAP_MIN = 1.0
OVERLAP_CLEAN = 2.0


@dataclass(frozen=True)
class Advice:
    """Un jeu de paramètres recommandé, avec sa raison d'être."""
    material: str
    goal: str
    frequency_khz: float
    pulse_width_ns: int
    speed_mm_s: float
    #: Ce que ces valeurs cherchent à obtenir, en une phrase.
    why: str = ''
    #: D'où vient la recommandation.
    source: str = ''

    def speed_mm_min(self) -> float:
        return self.speed_mm_s * 60.0

    def speed_m_min(self) -> float:
        return self.speed_mm_s * 0.06

    def pitch_mm(self) -> float:
        """Pas entre deux impulsions : v / f."""
        if self.frequency_khz <= 0:
            return 0.0
        return self.speed_mm_s / (self.frequency_khz * 1000.0)

    def overlap(self) -> float:
        """Recouvrement : combien de fois le spot couvre le pas."""
        pas = self.pitch_mm()
        return SPOT_MM / pas if pas > 0 else 0.0

    def label(self) -> str:
        return f'{self.material} — {self.goal}'

    def couple(self) -> str:
        return f'{self.frequency_khz:g}-{self.pulse_width_ns:g}'


@dataclass
class Verdict:
    """Ce que l'audit d'une recommandation a trouvé."""
    advice: Advice
    level: str = TENU
    #: Plage utile de la forme d'onde retenue, en kHz : sa coupure, et sa
    #: fréquence maximale. `None` au-delà de la plus longue.
    f_min_khz: float | None = None
    f_max_khz: float | None = None
    notes: list[str] = field(default_factory=list)

    def kept(self) -> bool:
        return self.level != REFUSE


#: Durée d'impulsion la plus longue que la source produise, en ns.
TAU_MAX_NS = 500

#: Part de puissance en deçà de laquelle une fréquence sous la coupure
#: mérite une réserve. À 35 kHz pour une coupure de 37, la perte est de
#: 5 % : rien qui se voie sur la pièce.
SHARE_MIN = 0.9


def audit(advice: Advice) -> Verdict:
    """Confronte une recommandation à ce que la machine sait faire.

    **Deux degrés, et ils ne disent pas la même chose.**

    *Refusé* est réservé à ce que la machine ne fera pas : une durée
    d'impulsion que la source ne produit pas, une fréquence au-delà de
    celle qu'elle tient, une vitesse que les axes n'atteignent pas.

    *Réserve* couvre ce que la machine fera **autrement qu'annoncé** :
    une fréquence sous la coupure de la forme d'onde, où la source baisse
    sa puissance ; une durée qui n'est pas une de ses formes d'onde ; un
    pas d'impulsion plus large que le spot.

    Au-dessus de la coupure, il n'y a rien à redire : c'est la plage
    normale. Voir `couples.WAVEFORMS`.
    """
    verdict = Verdict(advice=advice)

    def abaisser(niveau: str) -> None:
        rang = {TENU: 0, RESERVE: 1, REFUSE: 2}
        if rang[niveau] > rang[verdict.level]:
            verdict.level = niveau

    if advice.pulse_width_ns > TAU_MAX_NS + 1e-9:
        verdict.level = REFUSE
        verdict.notes.append(
            f'Impulsion de {advice.pulse_width_ns:g} ns : au-delà des '
            f'{TAU_MAX_NS} ns de la source.')
        return verdict

    onde = couples.waveform(advice.pulse_width_ns)
    verdict.f_min_khz, verdict.f_max_khz = onde.cutoff_khz, onde.max_khz()
    tau_ref = onde.pulse_width_ns
    if advice.frequency_khz > onde.max_khz() + 1e-9:
        abaisser(REFUSE)
        verdict.notes.append(
            f'{advice.frequency_khz:g} kHz : à {tau_ref:g} ns, la source '
            f's\'arrête à {onde.max_khz():g} kHz.')

    if advice.speed_mm_min() > V_MAX_MM_MIN + 1e-6:
        abaisser(REFUSE)
        verdict.notes.append(
            f'{advice.speed_m_min():.0f} m/min dépasse les '
            f'{V_MAX_MM_MIN * 0.001:.0f} m/min des axes optiques.')

    if tau_ref != advice.pulse_width_ns:
        abaisser(RESERVE)
        verdict.notes.append(
            f'{advice.pulse_width_ns:g} ns n\'est pas une des '
            f'{len(couples.WAVEFORMS)} formes d\'onde ; la plus proche est '
            f'{tau_ref:g} ns.')

    part = couples.power_share(advice.frequency_khz, advice.pulse_width_ns)
    if part < 0.995:
        if part < SHARE_MIN:
            abaisser(RESERVE)
        verdict.notes.append(
            f'{advice.frequency_khz:g} kHz est sous la coupure de la forme '
            f'd\'onde {tau_ref:g} ns ({onde.cutoff_khz:g} kHz) : la source '
            f'ne donnera que {part * 100:.0f} % de la puissance réglée, '
            f'sans plus d\'énergie par tir.')

    recouvrement = advice.overlap()
    if recouvrement and recouvrement < OVERLAP_MIN:
        abaisser(RESERVE)
        verdict.notes.append(
            f'Pas d\'impulsion {advice.pitch_mm():.4f} mm pour un spot de '
            f'{SPOT_MM:g} mm : impulsions disjointes, marquage pointillé.')
    elif recouvrement and recouvrement < OVERLAP_CLEAN:
        verdict.notes.append(
            f'Recouvrement {recouvrement:.1f}× seulement : correct, mais '
            f'2× est la règle d\'un marquage propre.')
    elif recouvrement > 12:
        verdict.notes.append(
            f'Recouvrement {recouvrement:.0f}× : chaque point de la pièce '
            f'reçoit autant d\'impulsions. Cohérent pour noircir ou '
            f'nettoyer, mais beaucoup de chaleur — à essayer sur chute.')
    return verdict


#: Recommandations soumises à l'audit.
#:
#: Elles viennent d'un assistant conversationnel interrogé sur les
#: réglages MOPA, et sont conservées **telles qu'elles ont été données**,
#: y compris celles que l'audit refuse : c'est l'audit qui tranche, et
#: masquer ce qui ne passe pas priverait de la raison pour laquelle cela
#: ne passe pas.
#:
#: La physique qu'elles invoquent est juste, et vaut d'être retenue :
#:
#: * **impulsion courte** (2 à 13 ns) — forte puissance de crête, peu de
#:   chaleur transmise : marquage fin, sans bavure ni relief ;
#: * **impulsion longue** (200 à 500 ns) — l'énergie s'accumule : c'est
#:   ainsi qu'on creuse ou qu'on fait fondre.
#:
#: Confrontées à la table du fabricant, cinq sur sept tiennent telles
#: quelles. Les deux autres n'ont qu'un défaut d'ajustement : 25 kHz est
#: sous la coupure de 500 ns, et 10 ns n'est pas une forme d'onde.
SUGGESTED: tuple[Advice, ...] = (
    Advice('Acier (inox, carbone)', 'gravure profonde 3D',
           35, 500, 400,
           'Maximiser l\'énergie par impact pour éjecter le plus de '
           'matière à chaque tir.', 'assistant'),
    Advice('Acier (inox, carbone)', 'marquage noir intense',
           180, 30, 600,
           'L\'impulsion courte carbonise la surface sans la faire '
           'gonfler ni creuser.', 'assistant'),
    Advice('Acier inox', 'marquage couleur',
           1000, 6, 1500,
           'Impulsions ultra-courtes et cadence élevée : une couche '
           'd\'oxydation nanométrique qui diffracte la lumière.',
           'assistant'),
    Advice('Laiton et métaux précieux', 'gravure profonde',
           25, 500, 300,
           'Le laiton dissipe vite : il faut le maximum de durée '
           'd\'impulsion pour transférer l\'énergie avant qu\'elle ne '
           'parte dans la masse.', 'assistant'),
    Advice('Laiton', 'nettoyage, polissage de fond',
           1200, 4, 2000,
           'Puissance de crête infime : vaporiser les micro-rugosités '
           'pour rendre le fond brillant.', 'assistant'),
    Advice('Aluminium', 'marquage noir profond',
           500, 10, 500,
           'Micro-structures qui piègent la lumière, sans faire fondre '
           'le métal.', 'assistant'),
    Advice('Aluminium', 'marquage blanc givré',
           80, 100, 1200,
           'Blanchir et nettoyer la surface de l\'alu brut.',
           'assistant'),
)


def audited() -> list[Verdict]:
    """Toutes les recommandations, auditées, les tenues d'abord."""
    rang = {TENU: 0, RESERVE: 1, REFUSE: 2}
    return sorted((audit(a) for a in SUGGESTED),
                  key=lambda v: (rang[v.level], v.advice.material))


def corrected(advice: Advice) -> Advice | None:
    """La recommandation ramenée sur un couple que la source tient.

    Deux gestes, dans cet ordre :

    1. la durée d'impulsion est **ramenée à la forme d'onde la plus
       proche** — une valeur intermédiaire n'existe simplement pas ;
    2. la fréquence est **ramenée dans la plage** de cette forme d'onde :
       remontée à sa coupure si elle était nettement dessous, rabattue à
       son maximum si elle le dépassait.

    Entre les deux, elle n'est pas touchée : toute la plage est bonne.

    Rend `None` quand il n'y a rien à corriger.
    """
    import dataclasses
    onde = couples.waveform(advice.pulse_width_ns)
    tau = onde.pulse_width_ns
    f = min(advice.frequency_khz, onde.max_khz())
    if couples.power_share(f, tau) < SHARE_MIN:
        f = onde.cutoff_khz
    if (tau == advice.pulse_width_ns
            and abs(f - advice.frequency_khz) < 1e-9):
        return None
    changes = []
    if tau != advice.pulse_width_ns:
        changes.append(f'impulsion {advice.pulse_width_ns:g} → {tau:g} ns')
    if abs(f - advice.frequency_khz) > 1e-9:
        changes.append(f'{advice.frequency_khz:g} → {f:g} kHz')
    return dataclasses.replace(
        advice, frequency_khz=f, pulse_width_ns=int(tau),
        source=' · '.join([advice.source] + changes))
