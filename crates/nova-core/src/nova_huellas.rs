//! Huellas de lo publicado con la beta 6 de Nova Launcher, fijadas al compilar.
//!
//! Esa versión salió sin los archivos `.sig`, así que ninguna lista descargada se puede dar por buena.
//! Con la huella dentro del programa, un archivo cambiado se rechaza igual que con la firma.

pub const MENUS: [(&str, &str); 24] = [
    ("1.20", "6f0a7f375975936c7ee3ab6d280fcfd075b04c8b76694ccb148257248985a161"),
    ("1.20.1", "c7549bd6ad071a7bceace82d2dcb68c37bee9ea78e289d016e310ef32c26f9ab"),
    ("1.20.2", "8b20717cc5f795cb68876577e8b5a6c1403e63da62d6b5d97e166a15159faddd"),
    ("1.20.3", "6d8f10f46c27b34c0be575074d8c3bcef53d603995f520a9b25dc7d125892d3f"),
    ("1.20.4", "2a38682e844ac314ae3f29e8c6b7152e30b185654d370cca8150c9400a0da9c7"),
    ("1.20.5", "09abc24910e7f7aca6008bb2f3c3718ff0b113733aab5b787a0aa95b5125fb21"),
    ("1.20.6", "a1fc840870ae17be447032c37df5d825244cf909cd28916e7a88ae527da59514"),
    ("1.21", "eef4567173f69c186f84d2b9b7d8ad67bd8121b15da4da3843f7a429bd1d5ea5"),
    ("1.21.1", "dd413c0e35d1ea12a38d7609446f4861ea412fbeef166ca75e29b6afbf8f383d"),
    ("1.21.10", "a8dde58a672e599f68e47eb7d7504d4e10fa2d1448f10063546b5fb08f88a7b7"),
    ("1.21.11", "02963ccfd45bfb47c21ad94b48c0ca99ca1a760ad9233d69ae70119e1cb9e31c"),
    ("1.21.2", "b57effb0cd7fb07fb59c6b35cf2a17eb281d18b85f591a5942680cce9cd976ab"),
    ("1.21.3", "8d65a5e4f0e81e5006f150f3eb82a32a6a85cfc9d94a6ac9b635381fb608c5a8"),
    ("1.21.4", "3aafb66a3a22455815a06e0dfaf1bbee439651c8cbb57c4fd819353b3ad2f0a9"),
    ("1.21.5", "b930af5ecd6eaf5e577de577785991d0bc533832ad771827beb945e508aa4d3b"),
    ("1.21.6", "673dfbf70b42d68bfc9745def6b8d2a0fe22e73c6204f29ea8d0ebcf40b0771e"),
    ("1.21.7", "18c45b9123cacc81125b8511f7f240b902f032697eaa92bc0d04400e4fc0c03f"),
    ("1.21.8", "c6741b2bca412ebadf7fdabfd72f46dd8097a1166a7772f02a16d48c78b2e3b1"),
    ("1.21.9", "c09f884a6ac79f992259d7589d012ef6eba8a47a612a5fb7f0813bd11cc032c5"),
    ("26.1", "295b75ccab4affa2720678f99c18911324344d6e032b4f5b0104ffe63201d0ec"),
    ("26.1.1", "bc146a25adb51c3bc71100547c86670563787f353d4dede2ffe98957a72bc0ae"),
    ("26.1.2", "a37c6e6be1f970d80b08a34af4d06a62fd78c02e1b0b3993cab2d5fa09265943"),
    ("26.2", "4920e261573beab08c7d0889f9a106bfacf9dc1be4a9b51d112fd1199afe0a23"),
    ("26.3", "876ab63d2c19cf7de3cd7dd5f3883346eaa6a3e9e59b83c060ad09e426efe995"),
];
pub const NOTAS: &str = "· Logros en el juego, perfil, perfiles por persona y ayuda\n• Logros en el juego: el menú de Nova (título y pausa) tiene el botón «Logros» con una cuadrícula, filtros por…\n• Pestaña «Perfil»: tu skin en 3D, nombre, horas totales, instancia y versión más jugadas, logros y platino. Eliges 3…\n• Perfiles por persona en el mismo PC: cada perfil tiene su carpeta con cuentas, tema, ajustes, menú de Nova, logros,…\n• Pestaña «Ayuda» con buscador y los problemas típicos (Java, gráfica integrada, antivirus/SmartScreen, sin conexión,…\n• El PIN es una puerta del launcher, no cifra los archivos del disco.";
pub const FONDOS: [(&str, &str, u64); 3] = [
    ("nova-bg.nvb", "d4de49e63fef32a5257105a4dec0d777f92aec4cbd55442e7fdb64d0585f334c", 30438160),
    ("nova-earth.nvb", "1b3ead211e11fb79f675d0f57468cc758aff73887e49a4ea41b143f1699dfa46", 38504655),
    ("nova-nebulosa.nvb", "c14ee87579e74c65f5fa6679be62af178e36b19c12d82a8dc0b8337222982f50", 42454015),
];
