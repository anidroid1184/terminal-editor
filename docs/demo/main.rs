use std::collections::HashMap;

/// Una lectura del taller.
#[derive(Debug, Clone)]
struct Lectura {
    sensor: String,
    temperatura: f32,
    minuto: u32,
}

impl Lectura {
    fn nueva(sensor: &str, temperatura: f32, minuto: u32) -> Self {
        Self { sensor: sensor.to_string(), temperatura, minuto }
    }

    fn en_alerta(&self, max: f32) -> bool {
        self.temperatura > max
    }
}

fn promedio(datos: &[Lectura]) -> Option<f32> {
    if datos.is_empty() {
        return None;
    }
    let suma: f32 = datos.iter().map(|l| l.temperatura).sum();
    Some(suma / datos.len() as f32)
}

fn main() {
    let datos = vec![
        Lectura::nueva("horno", 26.4, 0),
        Lectura::nueva("horno", 28.1, 5),
        Lectura::nueva("bodega", 19.7, 5),
    ];

    // Agrupar por sensor
    let mut grupos: HashMap<&str, Vec<&Lectura>> = HashMap::new();
    for l in &datos {
        grupos.entry(&l.sensor).or_default().push(l);
    }

    for (nombre, lecturas) in &grupos {
        let alertas = lecturas.iter().filter(|l| l.en_alerta(27.5)).count();
        println!("{nombre}: {} lecturas, {alertas} alertas", lecturas.len());
    }

    match promedio(&datos) {
        Some(p) => println!("Promedio: {p:.1} °C"),
        None => println!("Todavía no hay datos"),
    }
}
