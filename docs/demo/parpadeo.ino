#include <Arduino.h>

const int LED = LED_BUILTIN;
unsigned long ultimo = 0;
bool encendido = false;

void setup() {
  pinMode(LED, OUTPUT);
  Serial.begin(9600);
}

void loop() {
  // Sin delay(): la placa sigue libre para leer sensores
  if (millis() - ultimo >= 500) {
    ultimo = millis();
    encendido = !encendido;
    digitalWrite(LED, encendido ? HIGH : LOW);
    Serial.println(encendido);
  }
}
