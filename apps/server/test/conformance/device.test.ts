import { defineDeviceConformance } from '@beatseam/conformance';
import { createTsBackend } from './tsBackend.js';

defineDeviceConformance(createTsBackend());
