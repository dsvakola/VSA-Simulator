void setup() { Serial.begin(115200); pinMode(LEDPIN, OUTPUT); Serial.println("start"); }
void loop() { digitalWrite(LEDPIN, HIGH); Serial.println("ON"); delay(500); digitalWrite(LEDPIN, LOW); Serial.println("OFF"); delay(500); }
