"""Genera lecturas de temperatura para probar sin la placa."""
import math
import random

BASE = 22.0


class Sensor:
    def __init__(self, nombre, ruido=0.4):
        self.nombre = nombre
        self.ruido = ruido

    def leer(self, minuto):
        # Una onda lenta más un poco de ruido
        onda = math.sin(minuto / 30) * 4
        temperatura = BASE + onda + random.uniform(-self.ruido, self.ruido)
        return round(temperatura, 1)


def main():
    horno = Sensor("horno", ruido=1.2)
    for minuto in range(0, 60, 5):
        print(f"{minuto:02d} min  {horno.leer(minuto)} °C")


if __name__ == "__main__":
    main()
