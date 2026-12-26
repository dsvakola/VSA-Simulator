// Arduino sketch used for the ATmega8 (MiniCore) and ATmega128 (MegaCore) tests:
// prints a greeting, blinks LED_BUILTIN (PB5) every 250 ms and reports A0.
volatile int presses = 0;
void onPress() { presses++; }
void setup() {
  Serial.begin(9600);
  pinMode(LED_BUILTIN, OUTPUT);
  pinMode(2, INPUT_PULLUP);
  Serial.println("Hello from the chip");
}
void loop() {
  static unsigned long last = 0;
  unsigned long now = millis();
  if (now - last >= 250) {
    last = now;
    digitalWrite(LED_BUILTIN, !digitalRead(LED_BUILTIN));
    Serial.print("ms=");
    Serial.print(now);
    Serial.print(" a0=");
    Serial.println(analogRead(A0));
  }
  if (Serial.available()) { Serial.print("echo "); Serial.println((char)Serial.read()); }
}
