#include <DHT.h>
DHT dht(DHTPIN, DHT11);
void setup() { Serial.begin(115200); dht.begin(); }
void loop() { delay(2000); Serial.print("T "); Serial.print(dht.readTemperature()); Serial.print(" H "); Serial.println(dht.readHumidity()); }
