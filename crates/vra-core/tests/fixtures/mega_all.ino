// Exercises the Mega 2560 hardware the simulator models.
#include <EEPROM.h>
#include <SPI.h>

volatile unsigned int extCount = 0;
volatile unsigned int pcCount = 0;
void onExt() { extCount++; }
ISR(PCINT2_vect) { pcCount++; }   // A8..A15

void setup() {
  Serial.begin(9600);
  Serial1.begin(9600);
  Serial2.begin(115200);
  Serial3.begin(4800);
  pinMode(13, OUTPUT);
  pinMode(37, INPUT_PULLUP);
  pinMode(22, OUTPUT);
  pinMode(49, OUTPUT);
  pinMode(18, INPUT_PULLUP);
  attachInterrupt(digitalPinToInterrupt(18), onExt, FALLING);
  PCICR |= 1 << PCIE2;
  PCMSK2 |= 1 << PCINT16;           // A8
  analogWrite(2, 64);    // timer 3 B
  analogWrite(4, 128);   // timer 0 B
  analogWrite(6, 32);    // timer 4 A
  analogWrite(9, 200);   // timer 2 B
  analogWrite(10, 100);  // timer 2 A
  analogWrite(11, 150);  // timer 1 A
  analogWrite(44, 30);   // timer 5 C
  analogWrite(46, 220);  // timer 5 A
  EEPROM.write(100, 42);
  EEPROM.write(4000, 7);
  SPI.begin();
  digitalWrite(53, LOW);
  SPI.transfer(0xA5);
  Serial.println("Mega ready");
  Serial1.println("Hello on Serial1");
  Serial2.println("Hello on Serial2");
  Serial3.println("Hello on Serial3");
  Serial.print("EEPROM=");
  Serial.print(EEPROM.read(100));
  Serial.print(",");
  Serial.println(EEPROM.read(4000));
}

void loop() {
  static unsigned long last = 0;
  digitalWrite(22, digitalRead(37));
  digitalWrite(49, !digitalRead(37));
  if (millis() - last >= 500) {
    last = millis();
    digitalWrite(13, !digitalRead(13));
    Serial.print("t=");
    Serial.print(last);
    Serial.print(" A0=");
    Serial.print(analogRead(A0));
    Serial.print(" A15=");
    Serial.print(analogRead(A15));
    Serial.print(" ext=");
    Serial.print(extCount);
    Serial.print(" pc=");
    Serial.println(pcCount);
  }
  while (Serial1.available()) {
    char c = Serial1.read();
    Serial.print("S1 got ");
    Serial.println(c);
  }
}
