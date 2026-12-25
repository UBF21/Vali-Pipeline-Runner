# State remoto obligatorio para aplicar

Estado: aceptada, 25 dic 2026

**Contexto.** Con state local en un runner efímero, el state se pierde y la siguiente corrida intenta crear todo de nuevo.

**Decisión.** S3 con `use_lockfile` en AWS y `azurerm` en Azure. Sin tabla DynamoDB. Sustituye al state local por defecto.

**Consecuencias.** Requiere Terraform 1.11 o superior para el bloqueo de S3 y crear el bucket una vez.
