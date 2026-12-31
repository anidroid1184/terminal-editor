const lista = document.querySelector(".lecturas");

async function cargar() {
  const res = await fetch("/api/lecturas");
  if (!res.ok) throw new Error(`Falló: ${res.status}`);
  return res.json();
}

function pintar(lecturas) {
  lista.innerHTML = "";
  for (const { sensor, temperatura } of lecturas) {
    const li = document.createElement("li");
    li.textContent = `${sensor}: ${temperatura} °C`;
    li.classList.toggle("alerta", temperatura > 27.5);
    lista.append(li);
  }
}

setInterval(() => cargar().then(pintar).catch(console.error), 5000);
