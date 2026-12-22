void setup() { Serial.begin(115200); pinMode(14, INPUT_PULLUP); pinMode(LEDPIN, OUTPUT); }
void loop() { int b = digitalRead(14); digitalWrite(LEDPIN, b == LOW); Serial.println(b); delay(300); }
