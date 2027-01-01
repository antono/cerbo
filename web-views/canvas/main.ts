import { mount } from 'svelte';
import { connect } from '../host/stores.svelte';
import { installLinkGuard } from '#lib/link-guard';
import Page from './Page.svelte';
import './page.css';

installLinkGuard();
mount(Page, { target: document.getElementById('app')! });
connect();
