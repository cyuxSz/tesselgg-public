for i, usar, juego, ver in (('En', 'Use in a game', 'Cork Karts', 'See the changes'), ('Es', 'Usar en un juego', 'Karts de Corcho', 'Ver los cambios')):
    corre('tab' + i, i, 'biblioteca', [(666, 326), (732, 759), (338, 636), (729, 497), (729, 497), (518, 553), (1107, 550)])
    corre('han' + i, i, 'handlers', [(usar,), (ver,)], alto=1060)
