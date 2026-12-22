/// Modelo lógico em memória, mantido para os consumidores da biblioteca.
/// O aplicativo usa apenas estados confirmados pelo dispositivo Tuya.
///
/// ```
/// use controle_lampada::Lampada;
/// let mut lampada = Lampada::new();
/// assert!(!lampada.esta_ligada());
/// lampada.ligar();
/// assert!(lampada.esta_ligada());
/// lampada.desligar();
/// assert!(!lampada.esta_ligada());
/// ```
#[derive(Debug, Default)]
pub struct Lampada {
    ligada: bool,
}

impl Lampada {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn ligar(&mut self) {
        self.ligada = true;
    }

    pub fn desligar(&mut self) {
        self.ligada = false;
    }

    pub fn esta_ligada(&self) -> bool {
        self.ligada
    }
}
