# Orquestar Terraform existente antes de generarlo

Estado: aceptada, 25 dic 2026

**Contexto.** Los proyectos reales ya tienen Terraform. Generar módulos es caro de mantener y no aporta al respaldo de CI.

**Decisión.** La etapa 0.4 ejecuta validate, plan y apply sobre carpetas existentes. Generar módulos pasa a 0.7.

**Consecuencias.** Un proyecto sin Terraform debe escribirlo a mano hasta entonces.
