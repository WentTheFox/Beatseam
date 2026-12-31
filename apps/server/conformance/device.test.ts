import { defineDeviceConformance } from '@beatseam/conformance';
import { createRustBackend } from './rustBackend.js';

defineDeviceConformance(createRustBackend());
