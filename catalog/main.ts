import { mount } from 'svelte';
import Catalog from './Catalog.svelte';
import './catalog.css';

mount(Catalog, { target: document.getElementById('app')! });
